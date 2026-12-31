using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;
using LibreHardwareMonitor.PawnIo;

namespace Dendro.PC
{
    // Everything this program reads. On an unknown motherboard, nothing is ever written.
    internal sealed class Sensors : IDisposable
    {
        private const int MostListed = 16;

        private readonly object gate = new object();
        private readonly Stopwatch clock = Stopwatch.StartNew();
        private readonly Mutex owner;
        private readonly Computer computer;
        private readonly List<IHardware> gpus = new List<IHardware>();
        private readonly List<IHardware> chips = new List<IHardware>();
        private readonly IHardware cpu;
        // Null on any motherboard but the one that was checked.
        private readonly Fans fans;
        private volatile Drive[] drives = new Drive[0];
        private bool disposed;

        private sealed class Drive
        {
            public string Name;
            public float? Temperature;
        }

        public Sensors()
        {
            if (!Environment.Is64BitProcess || typeof(Computer).Assembly.GetName().Version != new Version(0, 9, 6, 0))
                throw new Fault("hardware");
            if (!PawnIo.IsInstalled) throw new Fault("pawnio");
            bool created;
            owner = new Mutex(false, @"Global\Dendro.PC.Sensors", out created);
            if (!created)
            {
                owner.Dispose();
                throw new Fault("owner");
            }
            try
            {
                computer = new Computer(new Settings());
                // Opened with nothing enabled, so the motherboard is known before its chip is touched.
                computer.Open();
                computer.IsMotherboardEnabled = true;
                foreach (IHardware item in computer.Hardware)
                    foreach (IHardware child in item.SubHardware)
                        if (child.HardwareType == HardwareType.SuperIO) chips.Add(child);
                fans = Fans.Find(computer.SMBios.Board, chips);

                computer.IsCpuEnabled = true;
                computer.IsGpuEnabled = true;
                foreach (IHardware item in computer.Hardware)
                {
                    if (item.HardwareType == HardwareType.Cpu && cpu == null) cpu = item;
                    if (item.HardwareType == HardwareType.GpuNvidia || item.HardwareType == HardwareType.GpuAmd
                        || item.HardwareType == HardwareType.GpuIntel) gpus.Add(item);
                }
                // The first reading is the slow one.
                Read();
            }
            catch
            {
                try { if (computer != null) computer.Close(); }
                finally { owner.Dispose(); }
                throw;
            }
            var watch = new Thread(WatchDrives);
            watch.IsBackground = true;
            watch.Start();
        }

        public bool Active
        {
            get { lock (gate) { return fans != null && fans.Active; } }
        }

        // A drive can take seconds to answer. It must not hold up the fans.
        private void WatchDrives()
        {
            try
            {
                computer.IsStorageEnabled = true;
                while (true)
                {
                    var found = new List<Drive>();
                    foreach (IHardware item in computer.Hardware)
                    {
                        if (item.HardwareType != HardwareType.Storage || found.Count == MostListed) continue;
                        Refresh(item);
                        found.Add(new Drive
                        {
                            Name = item.Name,
                            Temperature = Pick(item, SensorType.Temperature, 1, 110, "Composite Temperature", "Temperature")
                        });
                    }
                    drives = found.ToArray();
                    Thread.Sleep(60000);
                }
            }
            catch { drives = new Drive[0]; }
        }

        // LibreHardwareMonitor keeps the last value of a sensor that stopped answering. The minimum,
        // cleared before each reading, tells whether a value has just been measured.
        internal static void Refresh(IHardware device)
        {
            foreach (ISensor sensor in device.Sensors)
            {
                sensor.ValuesTimeWindow = TimeSpan.Zero;
                sensor.ResetMin();
            }
            // Without fresh values the device counts as unreadable, which releases the fans.
            try { device.Update(); }
            catch { foreach (ISensor sensor in device.Sensors) sensor.ResetMin(); }
        }

        internal static bool Fresh(ISensor sensor, SensorType type, float min, float max)
        {
            // False as well for a missing value, for NaN and for the infinities.
            return sensor.SensorType == type && sensor.Min.HasValue && sensor.Value >= min && sensor.Value <= max;
        }

        // The first of these names that has just been measured.
        private static float? Pick(IHardware device, SensorType type, float min, float max, params string[] names)
        {
            foreach (string name in names)
                foreach (ISensor sensor in device.Sensors)
                    if (sensor.Name == name && Fresh(sensor, type, min, max)) return sensor.Value;
            return null;
        }

        private static float? Highest(IHardware device, SensorType type, float min, float max)
        {
            float? highest = null;
            foreach (ISensor sensor in device.Sensors)
                if (Fresh(sensor, type, min, max) && !(highest >= sensor.Value)) highest = sensor.Value;
            return highest;
        }

        public string Read()
        {
            lock (gate)
            {
                if (disposed) throw new Fault("stopped");
                if (fans != null) fans.BeforeRead();
                long start = clock.ElapsedMilliseconds;
                var json = new Json();
                json.Open("gpus", '[');
                foreach (IHardware gpu in gpus)
                {
                    Refresh(gpu);
                    json.Item('{').Text("name", gpu.Name)
                        .Flag("nvidia", gpu.HardwareType == HardwareType.GpuNvidia)
                        .Number("temperature", Pick(gpu, SensorType.Temperature, 1, 130, "GPU Core"))
                        .Number("watts", Pick(gpu, SensorType.Power, 0, 5000, "GPU Package", "GPU PPT", "GPU Power"))
                        .Number("mhz", Pick(gpu, SensorType.Clock, 1, 20000, "GPU Core"))
                        .Number("rpm", Highest(gpu, SensorType.Fan, 0, 30000))
                        .Close('}');
                }
                json.Close(']');

                float? temperature = null;
                json.Open("cpu", '{');
                if (cpu != null)
                {
                    Refresh(cpu);
                    temperature = Pick(cpu, SensorType.Temperature, 1, 130,
                        "Core (Tctl/Tdie)", "CPU Package", "Core (Tdie)", "Core (Tctl)", "CPU Cores", "Core Max");
                    json.Text("name", cpu.Name).Number("temperature", temperature)
                        .Number("watts", Pick(cpu, SensorType.Power, 0, 5000, "Package", "CPU Package"))
                        .Number("mhz", Highest(cpu, SensorType.Clock, 200, 20000));
                }
                json.Close('}');

                float? board = null;
                foreach (IHardware chip in chips)
                {
                    Refresh(chip);
                    board = board ?? Pick(chip, SensorType.Temperature, 1, 110, "Motherboard", "System", "System #1");
                }
                json.Number("board", board);
                json.Open("fans", '[');
                if (fans != null) fans.Write(json, temperature);
                else ListFans(json);
                json.Close(']');

                json.Open("drives", '[');
                foreach (Drive drive in drives)
                    json.Item('{').Text("name", drive.Name).Number("temperature", drive.Temperature).Close('}');
                json.Close(']');
                json.Text("control", fans == null ? "none" : fans.Conflict ? "conflict" : "ready");

                if (fans != null) fans.AfterRead(temperature, start, clock.ElapsedMilliseconds);
                return json.ToString();
            }
        }

        private void ListFans(Json json)
        {
            int listed = 0;
            for (int number = 0; number < chips.Count; ++number)
            {
                ISensor[] sensors = chips[number].Sensors;
                foreach (ISensor fan in sensors)
                {
                    if (!Fresh(fan, SensorType.Fan, 0, 30000) || ++listed > MostListed) continue;
                    float? duty = null;
                    foreach (ISensor control in sensors)
                        if (control.Index == fan.Index && Fresh(control, SensorType.Control, 0, 100)) duty = control.Value;
                    json.Item('{').Number("index", number * 32 + fan.Index).Text("name", fan.Name)
                        .Number("rpm", fan.Value).Number("duty", duty).Close('}');
                }
            }
        }

        public void Set(int index, int use, int duty)
        {
            lock (gate)
            {
                if (disposed || fans == null) throw new Fault("request");
                fans.Set(index, use, duty, clock.ElapsedMilliseconds);
            }
        }

        public void Release(int index)
        {
            lock (gate)
            {
                if (disposed || fans == null) throw new Fault("request");
                fans.Release(index);
            }
        }

        public void Restore()
        {
            lock (gate) { if (fans != null) fans.Restore(); }
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (disposed) return;
                disposed = true;
                try { Restore(); }
                finally { try { computer.Close(); } finally { owner.Dispose(); } }
            }
        }
    }

    // Nothing is kept from one session to the next.
    internal sealed class Settings : ISettings
    {
        public bool Contains(string key) { return false; }
        public void SetValue(string key, string value) { }
        public void Remove(string key) { }
        public string GetValue(string key, string fallback)
        {
            // Taking a fan first sends the value LibreHardwareMonitor remembers, which would be zero.
            // It is made to remember full speed.
            return key.StartsWith(Fans.Chip + "/control/", StringComparison.Ordinal)
                && key.EndsWith("/control/value", StringComparison.Ordinal) ? "100" : fallback;
        }
    }

    // Just enough to write a reading. The names come from the devices, so they are cut and escaped.
    internal sealed class Json
    {
        private readonly StringBuilder text = new StringBuilder("{", 2048);
        private bool first = true;

        private void Next()
        {
            if (!first) text.Append(',');
            first = false;
        }

        private StringBuilder Key(string key)
        {
            Next();
            return text.Append('"').Append(key).Append("\":");
        }

        public Json Open(string key, char bracket)
        {
            Key(key).Append(bracket);
            first = true;
            return this;
        }

        public Json Item(char bracket)
        {
            Next();
            text.Append(bracket);
            first = true;
            return this;
        }

        public Json Close(char bracket)
        {
            text.Append(bracket);
            first = false;
            return this;
        }

        public Json Number(string key, float? value)
        {
            Key(key).Append(value.HasValue ? Math.Round(value.Value, 1).ToString(CultureInfo.InvariantCulture) : "null");
            return this;
        }

        public Json Flag(string key, bool value)
        {
            Key(key).Append(value ? "true" : "false");
            return this;
        }

        public Json Text(string key, string value)
        {
            Key(key).Append('"');
            int length = 0;
            foreach (char c in (value ?? "").Trim())
            {
                if (Char.IsControl(c) || Char.IsSurrogate(c)) continue;
                if (++length > 60) break;
                if (c == '"' || c == '\\') text.Append('\\');
                text.Append(c);
            }
            text.Append('"');
            return this;
        }

        public override string ToString() { return text + "}"; }
    }
}
