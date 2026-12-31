using System;
using System.Diagnostics;
using System.IO;
using System.Text;

namespace Dendro.PC
{
    // A failure the program knows how to explain. Only the code travels.
    internal sealed class Fault : Exception
    {
        public readonly string Code;
        public Fault(string code) : base(code) { Code = code; }
    }

    // One short line of plain characters at a time. Neither end can make the other wait for ever.
    internal sealed class Transport
    {
        private const int Longest = 8192;
        private readonly Stream wire;
        private readonly byte[] buffer = new byte[32];

        public Transport(Stream wire) { this.wire = wire; }

        // Null when nothing came in time, or when the other end has gone.
        public string ReadLine(int timeout)
        {
            Stopwatch elapsed = Stopwatch.StartNew();
            int count = 0;
            while (count < buffer.Length)
            {
                int remaining = timeout - (int)elapsed.ElapsedMilliseconds;
                if (remaining <= 0) return null;
                var read = wire.ReadAsync(buffer, count, buffer.Length - count);
                if (!read.Wait(remaining) || read.Result == 0) return null;
                for (int end = count + read.Result; count < end; ++count)
                {
                    byte b = buffer[count];
                    if (b == 10 && count + 1 == end) return Encoding.ASCII.GetString(buffer, 0, count);
                    if (b < 32 || b > 126) throw new Fault("request");
                }
            }
            throw new Fault("request");
        }

        public void WriteLine(string line)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(line + "\n");
            if (bytes.Length > Longest || !wire.WriteAsync(bytes, 0, bytes.Length).Wait(2000)) throw new IOException();
        }
    }
}
