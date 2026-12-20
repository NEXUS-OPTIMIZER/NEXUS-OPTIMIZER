// Reads the processor and motherboard sensors with LibreHardwareMonitor and prints one line of JSON a second.
// It never sets anything. It ends when its input closes, which happens when NEXUS closes.
// Built by build.rs with the C# 5 compiler that is part of Windows; the libraries are embedded in the EXE.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;

static class Program
{
    static int Main()
    {
        AppDomain.CurrentDomain.AssemblyResolve += delegate(object o, ResolveEventArgs e)
        {
            using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream(new AssemblyName(e.Name).Name + ".dll"))
            {
                if (s == null) return null;
                byte[] b = new byte[s.Length];
                int n = 0;
                while (n < b.Length) n += s.Read(b, n, b.Length - n);
                return Assembly.Load(b);
            }
        };
        return Reader.Run();
    }
}

static class Reader
{
    static readonly ManualResetEvent Closed = new ManualResetEvent(false);

    // separate, so that the library is needed only after the resolver is in place
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static int Run()
    {
        TextWriter o = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true };
        Thread t = new Thread(delegate() { Console.In.ReadToEnd(); Closed.Set(); });
        t.IsBackground = true;
        t.Start();
        Computer c = Start();
        try
        {
            int silent = 0, again = 0;
            do
            {
                string line = Line(c);
                o.WriteLine(line);
                // when another program reads the same sensor at the start, the library leaves the processor out for good
                silent = line.Contains("\"cpu\":null") ? silent + 1 : 0;
                if (silent == 3 && again < 5) { again++; silent = 0; c.Close(); c = Start(); }
            } while (!Closed.WaitOne(1000));
        }
        catch (IOException) { }
        catch (Exception e) { o.WriteLine("{\"error\":" + Text(e.Message) + "}"); return 1; }
        finally { c.Close(); }
        return 0;
    }

    static Computer Start()
    {
        Computer c = new Computer { IsCpuEnabled = true, IsMotherboardEnabled = true };
        c.Open();
        return c;
    }

    static string Text(string s)
    {
        StringBuilder b = new StringBuilder("\"");
        foreach (char ch in s ?? "") { if (ch == '"' || ch == '\\') b.Append('\\').Append(ch); else if (ch < ' ') b.Append(' '); else b.Append(ch); }
        return b.Append('"').ToString();
    }
    static string Number(float? v) { return v.HasValue && !float.IsNaN(v.Value) && !float.IsInfinity(v.Value) ? v.Value.ToString("0.0", CultureInfo.InvariantCulture) : "null"; }

    static string Line(Computer c)
    {
        string board = "", chip = "", cpu = "null";
        List<string> fans = new List<string>(), temps = new List<string>();
        foreach (IHardware h in c.Hardware)
        {
            h.Update();
            if (h.HardwareType == HardwareType.Cpu)
            {
                // AMD: Tctl/Tdie; Intel: the whole package; otherwise the hottest core
                float? best = null; int rank = 9;
                foreach (ISensor s in h.Sensors)
                {
                    if (s.SensorType != SensorType.Temperature || !s.Value.HasValue || s.Value.Value < 1 || s.Name.Contains("Distance")) continue;
                    int r = s.Name.Contains("Tctl") ? 0 : s.Name.Contains("Package") ? 1 : s.Name == "Core Max" ? 2 : 3;
                    if (r < rank || (r == rank && s.Value > best)) { rank = r; best = s.Value; }
                }
                cpu = Number(best);
            }
            if (h.HardwareType != HardwareType.Motherboard) continue;
            board = h.Name;
            foreach (IHardware x in h.SubHardware)
            {
                x.Update();
                if (chip == "") chip = x.Name;
                foreach (ISensor s in x.Sensors)
                {
                    string item = "{\"id\":" + Text(s.Identifier.ToString()) + ",\"name\":" + Text(s.Name) + ",\"value\":" + Number(s.Value) + "}";
                    if (s.SensorType == SensorType.Fan) fans.Add(item);
                    if (s.SensorType == SensorType.Temperature) temps.Add(item);
                }
            }
        }
        return "{\"board\":" + Text(board) + ",\"chip\":" + Text(chip) + ",\"cpu\":" + cpu + ",\"fans\":[" + string.Join(",", fans) + "],\"temps\":[" + string.Join(",", temps) + "]}";
    }
}
