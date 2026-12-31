// The part of My PC that runs as administrator: it reads the sensors through LibreHardwareMonitor
// and, on the one motherboard this was checked on, sets the fans. It lives for one session, on the
// request of the user, and hands the fans back to the motherboard when it stops, whatever the reason.
//
// Compiled with the C# 5 compiler that comes with Windows, so nothing newer can be used here.
using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Pipes;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Principal;
using Microsoft.Win32.SafeHandles;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
[assembly: AssemblyTitle("Dendro · Capteurs")]
[assembly: AssemblyCompany("Dendro Studios")]
[assembly: AssemblyProduct("Dendro")]
[assembly: AssemblyVersion("1.0.0.0")]

namespace Dendro.PC
{
    internal static class Program
    {
        // An active curve is dropped when the program goes this long without asking for a reading.
        private const int Heartbeat = 4500;

        [DllImport("kernel32.dll")]
        private static extern bool GetNamedPipeServerProcessId(SafePipeHandle pipe, out uint pid);

        public static int Main(string[] args)
        {
            uint parent;
            if (!Valid(args, out parent)) return 2;
            CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
            AppDomain.CurrentDomain.AssemblyResolve += Resolve;
            try
            {
                using (var pipe = new NamedPipeClientStream(".", "Dendro.PC.Sensors." + args[0],
                    PipeDirection.InOut, PipeOptions.Asynchronous, TokenImpersonationLevel.Identification))
                {
                    pipe.Connect(5000);
                    uint server;
                    if (!GetNamedPipeServerProcessId(pipe.SafePipeHandle, out server) || server != parent) return 3;
                    var transport = new Transport(pipe);
                    try
                    {
                        Run(transport);
                        transport.WriteLine("OK");
                    }
                    catch (Exception error)
                    {
                        var fault = error as Fault;
                        transport.WriteLine("ERR " + (fault == null ? "hardware" : fault.Code));
                        return 4;
                    }
                }
                return 0;
            }
            catch { return 5; }
        }

        // The name of the pipe and the program allowed to answer on it, written in one way only.
        private static bool Valid(string[] args, out uint parent)
        {
            Guid nonce;
            parent = 0;
            return args.Length == 2
                && Guid.TryParseExact(args[0], "N", out nonce) && nonce != Guid.Empty && args[0] == nonce.ToString("N")
                && UInt32.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out parent) && parent > 4
                && parent.ToString(CultureInfo.InvariantCulture) == args[1];
        }

        // The libraries are inside the program, where nothing can replace them.
        private static Assembly Resolve(object sender, ResolveEventArgs request)
        {
            string name = new AssemblyName(request.Name).Name;
            using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(name + ".dll"))
            {
                if (stream == null) return null;
                using (var copy = new MemoryStream())
                {
                    stream.CopyTo(copy);
                    return Assembly.Load(copy.ToArray());
                }
            }
        }

        // Kept apart so that its libraries are only looked for once Resolve is in place.
        [MethodImpl(MethodImplOptions.NoInlining)]
        private static void Run(Transport transport)
        {
            // Leaving this block, for any reason, gives the fans back.
            using (var sensors = new Sensors())
            {
                AppDomain.CurrentDomain.UnhandledException += delegate { sensors.Dispose(); };
                transport.WriteLine("READY 1");
                Stopwatch lastRead = Stopwatch.StartNew();
                while (true)
                {
                    int patience = sensors.Active ? Heartbeat - (int)lastRead.ElapsedMilliseconds : Heartbeat;
                    string request = transport.ReadLine(patience);
                    if (request == null || request == "stop") return;
                    string[] words = request.Split(' ');
                    if (request == "read")
                    {
                        string sample = sensors.Read();
                        lastRead.Restart();
                        transport.WriteLine(sample);
                        continue;
                    }
                    if (request == "reset") sensors.Restore();
                    else if (words.Length == 2 && words[0] == "release") sensors.Release(Number(words[1]));
                    else if (words.Length == 4 && words[0] == "set")
                        sensors.Set(Number(words[1]), Number(words[2]), Number(words[3]));
                    else if (request != "idle") throw new Fault("request");
                    transport.WriteLine("OK");
                }
            }
        }

        private static int Number(string text)
        {
            int value;
            if (text.Length > 3 || !Int32.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out value))
                throw new Fault("request");
            return value;
        }
    }
}
