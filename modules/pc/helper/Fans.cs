using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using LibreHardwareMonitor.Hardware;

namespace Dendro.PC
{
    // The seven fan outputs of the ASUS TUF GAMING B850-PLUS WIFI, the only motherboard on which
    // setting them was checked. The program decides the speeds; this refuses the dangerous ones.
    internal sealed class Fans
    {
        public const string Chip = "/lpc/nct6701d/0";
        private const string Maker = "ASUSTeK COMPUTER INC.";
        private const string Board = "TUF GAMING B850-PLUS WIFI";
        private const int Count = 7;
        // The output kept for a pump on this motherboard.
        private const int PumpOutput = 6;
        // The lowest speed for a fan, for the fans of a radiator and for a pump.
        private static readonly int[] Floors = { 40, 50, 80 };
        private const int Recent = 2000;
        private const float Hot = 85;

        private sealed class Channel
        {
            public IControl Control;
            public int? Rpm;
            public int? Duty;
            public bool Active;
            public int Use;
            public int Target;
            public int Mismatches;
            public bool WasHot;
        }

        private readonly IHardware chip;
        private readonly Channel[] channels;
        private float? temperature;
        private long measuredAt;

        public bool Conflict { get; private set; }
        public bool Active { get { return Array.Exists(channels, c => c.Active); } }

        private Fans(IHardware chip, Channel[] channels)
        {
            this.chip = chip;
            this.channels = channels;
        }

        // Null unless this is that motherboard, with its chip exactly as expected.
        public static Fans Find(BaseBoardInformation board, List<IHardware> chips)
        {
            if (board == null
                || !String.Equals(board.ManufacturerName, Maker, StringComparison.OrdinalIgnoreCase)
                || !String.Equals(board.ProductName, Board, StringComparison.OrdinalIgnoreCase)
                || chips.Count != 1 || chips[0].Identifier.ToString() != Chip) return null;
            var channels = new Channel[Count];
            foreach (ISensor sensor in chips[0].Sensors)
            {
                if (sensor.SensorType != SensorType.Control) continue;
                if (sensor.Index < 0 || sensor.Index >= Count || channels[sensor.Index] != null || sensor.Control == null
                    || sensor.Control.ControlMode != ControlMode.Undefined || sensor.Control.SoftwareValue != 100f) return null;
                channels[sensor.Index] = new Channel { Control = sensor.Control };
            }
            return Array.Exists(channels, c => c == null) ? null : new Fans(chips[0], channels);
        }

        // Two programs setting the same fans undo each other's work.
        private static bool OtherProgram()
        {
            // The former Dendro App holds this one while it uses the sensors.
            Mutex other;
            try
            {
                if (Mutex.TryOpenExisting(@"Global\Panorama.G9.NCT6701D", out other))
                {
                    other.Dispose();
                    return true;
                }
            }
            catch (UnauthorizedAccessException) { return true; }

            bool found = false;
            foreach (Process process in Process.GetProcesses())
            {
                string name = process.ProcessName;
                process.Dispose();
                found = found || name.Equals("FanControl", StringComparison.OrdinalIgnoreCase)
                    || name.Equals("FanControl.Service", StringComparison.OrdinalIgnoreCase)
                    || name.Equals("FanControlService", StringComparison.OrdinalIgnoreCase)
                    || name.Equals("AsusFanControlService", StringComparison.OrdinalIgnoreCase)
                    || name.Equals("ArmouryFanControlService", StringComparison.OrdinalIgnoreCase)
                    || name.IndexOf("FanXpert", StringComparison.OrdinalIgnoreCase) >= 0;
            }
            return found;
        }

        private void CheckConflict()
        {
            Conflict = OtherProgram();
            if (Conflict) throw new Fault("conflict");
        }

        public void BeforeRead()
        {
            temperature = null;
            if (Active) CheckConflict();
            else Conflict = OtherProgram();
        }

        // Called once the chip has just been read.
        public void Write(Json json, float? cpu)
        {
            foreach (Channel channel in channels) { channel.Rpm = null; channel.Duty = null; }
            foreach (ISensor sensor in chip.Sensors)
            {
                if (sensor.Index < 0 || sensor.Index >= Count) continue;
                if (Sensors.Fresh(sensor, SensorType.Fan, 0, 30000))
                    channels[sensor.Index].Rpm = (int)Math.Round(sensor.Value.Value);
                if (Sensors.Fresh(sensor, SensorType.Control, 0, 100))
                    channels[sensor.Index].Duty = (int)Math.Round(sensor.Value.Value);
            }
            for (int index = 0; index < Count; ++index)
            {
                Verify(channels[index], cpu);
                json.Item('{').Number("index", index).Text("name", "")
                    .Number("rpm", channels[index].Rpm).Number("duty", channels[index].Duty).Close('}');
            }
        }

        // The chip accepting a speed does not prove that the fan follows it.
        private static void Verify(Channel channel, float? cpu)
        {
            if (!channel.Active) return;
            if (!cpu.HasValue) throw new Fault("stale");
            if (!(channel.Rpm > 0) || !channel.Duty.HasValue) throw new Fault("lost");
            // The reading that finds the processor hot leaves the program one turn to answer.
            bool hot = cpu >= Hot && channel.Target < 100;
            if (hot && channel.WasHot) throw new Fault("hot");
            channel.WasHot = hot;
            // One reading can fall in the middle of a change.
            if (Math.Abs(channel.Duty.Value - channel.Target) <= 3) channel.Mismatches = 0;
            else if (++channel.Mismatches >= 2) throw new Fault("unconfirmed");
        }

        public void AfterRead(float? cpu, long start, long end)
        {
            if (end - start >= Recent)
            {
                if (Active) throw new Fault("stale");
                return;
            }
            temperature = cpu;
            measuredAt = start;
        }

        public void Set(int index, int use, int duty, long now)
        {
            if (index < 0 || index >= Count || use < 0 || use >= Floors.Length || duty > 100
                || duty < (index == PumpOutput ? 80 : Floors[use])) throw new Fault("request");
            Channel channel = channels[index];
            if (channel.Active && channel.Use != use) throw new Fault("request");
            if (!channel.Active) CheckConflict();
            if (!temperature.HasValue || now - measuredAt >= Recent) throw new Fault("stale");
            if (temperature >= Hot && duty != 100) throw new Fault("hot");
            if (!(channel.Rpm > 0) || !channel.Duty.HasValue) throw new Fault("lost");
            if (channel.Active && channel.Target == duty) return;
            if (!channel.Active && channel.Control.SoftwareValue != 100f) throw new Fault("hardware");
            // Marked first, so it is given back even when the change fails half-way.
            channel.Active = true;
            channel.Use = use;
            channel.Target = duty;
            channel.Control.SetSoftware(duty);
        }

        public void Release(int index)
        {
            if (index < 0 || index >= Count) throw new Fault("request");
            if (channels[index].Active) Release(channels[index]);
        }

        private static void Release(Channel channel)
        {
            // Full speed is left in memory for the next time this fan is taken.
            try
            {
                if (channel.Control.ControlMode == ControlMode.Software && channel.Control.SoftwareValue != 100f)
                    channel.Control.SetSoftware(100);
            }
            finally { channel.Control.SetDefault(); }
            channel.Active = false;
            channel.Mismatches = 0;
            channel.WasHot = false;
            // What was measured under our control says nothing about what follows.
            channel.Rpm = null;
            channel.Duty = null;
        }

        public void Restore()
        {
            temperature = null;
            bool failed = false;
            foreach (Channel channel in channels)
            {
                if (!channel.Active) continue;
                try { Release(channel); }
                catch { failed = true; }
            }
            if (failed) throw new Fault("restore");
        }
    }
}
