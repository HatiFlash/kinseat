using System.Diagnostics;
using System.Management;
using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using Microsoft.Extensions.Options;
using MultiSeat.Service.Configuration;
using MultiSeat.Service.Sessions;
using MultiSeat.Shared.Models;

namespace MultiSeat.Service.Monitoring;

/// <summary>
/// Aggregates system-wide metrics for the dashboard.
/// Stateful singleton — samples CPU/network deltas between calls.
/// </summary>
public sealed class MetricsCollector : IDisposable
{
    private readonly GpuMonitor _gpu;
    private readonly RdpWrapper _rdpWrapper;
    private readonly MultiSeatOptions _options;
    private readonly ILogger<MetricsCollector> _logger;

    private const long RdpCheckIntervalMs = 30_000;
    private bool? _rdpActive;
    private long _rdpCheckedAt;

    private readonly object _sync = new();
    private PerformanceCounter? _cpuCounter;
    private string _cpuName = string.Empty;

    private readonly Dictionary<int, (TimeSpan cpu, DateTime time)> _lastProcSample = new();
    private readonly Dictionary<string, (long rx, long tx)> _lastNetSample = new();
    private DateTime _lastNetSampleTime = DateTime.MinValue;

    public MetricsCollector(
        GpuMonitor gpu,
        RdpWrapper rdpWrapper,
        IOptions<MultiSeatOptions> options,
        ILogger<MetricsCollector> logger)
    {
        _gpu = gpu;
        _rdpWrapper = rdpWrapper;
        _options = options.Value;
        _logger = logger;
        InitCpuCounter();
        InitCpuName();
    }

    private void InitCpuCounter()
    {
        try
        {
            _cpuCounter = new PerformanceCounter("Processor", "% Processor Time", "_Total", readOnly: true);
            _cpuCounter.NextValue(); // first read always 0
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Could not initialize CPU performance counter");
        }
    }

    private void InitCpuName()
    {
        try
        {
            using var searcher = new ManagementObjectSearcher("SELECT Name FROM Win32_Processor");
            foreach (ManagementObject obj in searcher.Get())
            {
                _cpuName = obj["Name"]?.ToString()?.Trim() ?? string.Empty;
                break;
            }
        }
        catch { /* non-critical */ }
    }

    /// <param name="includeProcesses">
    /// Also list the busiest processes. That walks every process and the whole TCP table, which
    /// is by far the most expensive part, so callers that do not show it leave it out.
    /// </param>
    /// <remarks>
    /// Serialized: rates are computed from the previous sample, and the pipe serves several
    /// clients at once over collections that are not thread-safe.
    /// </remarks>
    public SystemStatus Collect(SeatManager seatManager, bool includeProcesses = true)
    {
        lock (_sync) return CollectCore(seatManager, includeProcesses);
    }

    private SystemStatus CollectCore(SeatManager seatManager, bool includeProcesses)
    {
        GetPhysicalMemory(out var totalMb, out var availMb);
        var gpu = _gpu.Query();

        var cpu = CollectCpu();
        var (network, topProcesses) = CollectNetworkAndProcesses(includeProcesses);
        var disks = CollectDisks();

        int memPct = totalMb > 0 ? (int)((totalMb - availMb) * 100 / totalMb) : 0;
        var rdpActive = MultiSessionActive();
        var health = ComputeHealth(
            cpu?.UtilizationPercent ?? 0,
            memPct,
            gpu?.UtilizationPercent ?? 0,
            seatManager.ActiveSeatCount,
            rdpActive);

        return new SystemStatus
        {
            ActiveSeats = seatManager.ActiveSeatCount,
            // Report the limit that is actually ENFORCED — MultiSeat:MaxSeats, the value
            // SeatManager rejects provisioning against. Leaving this unset fell back to the
            // model's default of Constants.MaxSeats (the architectural ceiling used to carve
            // port blocks), so the dashboard advertised 8 seats on a host configured for 4.
            MaxSeats = _options.MaxSeats,
            Gpu = gpu,
            Cpu = cpu,
            Network = network,
            TopProcesses = topProcesses,
            Disks = disks,
            Health = health,
            WindowsBuild = Environment.OSVersion.VersionString,
            RdpWrapperActive = rdpActive,
            SystemMemoryMb = totalMb,
            AvailableMemoryMb = availMb
        };
    }

    // The check queries TermService and parses the whole rdpwrap.ini. Its answer only changes with
    // a Windows update or a reinstall, so there is no point repeating it at every poll.
    private bool MultiSessionActive()
    {
        var now = Environment.TickCount64;
        if (_rdpActive is not { } known || now - _rdpCheckedAt >= RdpCheckIntervalMs)
        {
            _rdpActive = known = _rdpWrapper.EnsureMultiSession();
            _rdpCheckedAt = Environment.TickCount64;
        }
        return known;
    }

    private CpuInfo CollectCpu()
    {
        int utilPct = 0;
        try
        {
            if (_cpuCounter != null)
                utilPct = (int)_cpuCounter.NextValue();
        }
        catch { /* non-critical */ }

        return new CpuInfo
        {
            Name = _cpuName,
            UtilizationPercent = utilPct,
            LogicalCores = Environment.ProcessorCount
        };
    }

    private (NetworkInfo network, List<TopProcess> processes) CollectNetworkAndProcesses(bool includeProcesses)
    {
        long rxPerSec = 0, txPerSec = 0;
        string primaryAdapter = string.Empty;

        try
        {
            var now = DateTime.UtcNow;
            var elapsed = (now - _lastNetSampleTime).TotalSeconds;

            var interfaces = NetworkInterface.GetAllNetworkInterfaces()
                .Where(n => n.OperationalStatus == OperationalStatus.Up
                         && n.NetworkInterfaceType != NetworkInterfaceType.Loopback)
                .ToList();

            var primary = interfaces
                .OrderByDescending(n => n.GetIPv4Statistics().BytesReceived)
                .FirstOrDefault();
            primaryAdapter = primary?.Name ?? string.Empty;

            if (elapsed > 0.5 && _lastNetSampleTime != DateTime.MinValue)
            {
                foreach (var iface in interfaces)
                {
                    var stats = iface.GetIPv4Statistics();
                    if (_lastNetSample.TryGetValue(iface.Id, out var last))
                    {
                        rxPerSec += (long)((stats.BytesReceived - last.rx) / elapsed);
                        txPerSec += (long)((stats.BytesSent - last.tx) / elapsed);
                    }
                }
            }

            _lastNetSample.Clear();
            foreach (var iface in interfaces)
            {
                var stats = iface.GetIPv4Statistics();
                _lastNetSample[iface.Id] = (stats.BytesReceived, stats.BytesSent);
            }
            _lastNetSampleTime = now;
        }
        catch { /* non-critical */ }

        var network = new NetworkInfo
        {
            PrimaryAdapter = primaryAdapter,
            BytesReceivedPerSec = Math.Max(0, rxPerSec),
            BytesSentPerSec = Math.Max(0, txPerSec)
        };
        var topProcesses = new List<TopProcess>();
        if (!includeProcesses) return (network, topProcesses);
        try
        {
            var now = DateTime.UtcNow;
            var procs = Process.GetProcesses();
            var cpuPcts = new Dictionary<int, double>();

            foreach (var proc in procs)
            {
                try
                {
                    var cpuTime = proc.TotalProcessorTime;
                    if (_lastProcSample.TryGetValue(proc.Id, out var last))
                    {
                        var elapsed = (now - last.time).TotalSeconds;
                        if (elapsed > 0)
                            cpuPcts[proc.Id] = (cpuTime - last.cpu).TotalSeconds
                                               / (elapsed * Environment.ProcessorCount) * 100.0;
                    }
                    _lastProcSample[proc.Id] = (cpuTime, now);
                }
                catch { /* process may have exited */ }
            }

            var liveIds = procs.Select(p => p.Id).ToHashSet();
            foreach (var key in _lastProcSample.Keys.Where(k => !liveIds.Contains(k)).ToList())
                _lastProcSample.Remove(key);

            var connCounts = GetTcpConnectionCountByPid();

            topProcesses = procs
                .Where(p => cpuPcts.ContainsKey(p.Id))
                .OrderByDescending(p => cpuPcts[p.Id])
                .Take(5)
                .Select(p =>
                {
                    long memMb = 0;
                    try { memMb = p.WorkingSet64 / (1024 * 1024); } catch { }
                    connCounts.TryGetValue(p.Id, out var conns);
                    return new TopProcess
                    {
                        Pid = p.Id,
                        Name = p.ProcessName,
                        CpuPercent = Math.Round(cpuPcts[p.Id], 1),
                        MemoryMb = memMb,
                        NetworkConnections = conns
                    };
                })
                .ToList();

            foreach (var p in procs) { try { p.Dispose(); } catch { } }
        }
        catch { /* non-critical */ }

        return (network, topProcesses);
    }

    private static Dictionary<int, int> GetTcpConnectionCountByPid()
    {
        var result = new Dictionary<int, int>();
        try
        {
            using var searcher = new ManagementObjectSearcher(
                @"ROOT\StandardCimv2",
                "SELECT OwningProcess FROM MSFT_NetTCPConnection");
            foreach (ManagementObject obj in searcher.Get())
            {
                using (obj)
                {
                    var pid = Convert.ToInt32(obj["OwningProcess"]);
                    result[pid] = result.TryGetValue(pid, out var c) ? c + 1 : 1;
                }
            }
        }
        catch { /* WMI may not be available */ }
        return result;
    }

    private static List<DiskInfo> CollectDisks()
    {
        var disks = new List<DiskInfo>();
        try
        {
            foreach (var drive in DriveInfo.GetDrives()
                .Where(d => d.IsReady && d.DriveType == DriveType.Fixed))
            {
                var totalMb = drive.TotalSize / (1024 * 1024);
                var freeMb = drive.AvailableFreeSpace / (1024 * 1024);
                disks.Add(new DiskInfo
                {
                    Name = drive.Name,
                    Label = drive.VolumeLabel,
                    TotalMb = totalMb,
                    FreeMb = freeMb,
                    UsedPercent = totalMb > 0 ? (int)((totalMb - freeMb) * 100 / totalMb) : 0
                });
            }
        }
        catch { /* non-critical */ }
        return disks;
    }

    /// <summary>
    /// Turn raw utilisation into the number the dashboard shows.
    ///
    /// Internal so it can be asserted: a health score is a claim about the host, and every way of
    /// being wrong here is quiet. Report Healthy while the box is thrashing and nobody looks;
    /// report Critical on an idle host and the number stops being read at all.
    /// </summary>
    internal static HealthScore ComputeHealth(
        int cpuPct, int memPct, int gpuPct, int activeSeats, bool rdpActive)
    {
        var issues = new List<string>();
        int score = 100;

        if (cpuPct >= 90) { issues.Add($"CPU critical: {cpuPct}%"); score -= 30; }
        else if (cpuPct >= 75) { issues.Add($"CPU high: {cpuPct}%"); score -= 15; }

        if (memPct >= 90) { issues.Add($"Memory critical: {memPct}%"); score -= 25; }
        else if (memPct >= 80) { issues.Add($"Memory high: {memPct}%"); score -= 10; }

        if (gpuPct >= 95) { issues.Add($"GPU near capacity: {gpuPct}%"); score -= 15; }

        if (!rdpActive) { issues.Add("RDP Wrapper inactive — multi-session unavailable"); score -= 30; }

        score = Math.Max(0, score);
        var status = score >= 70 ? HealthStatus.Healthy
                   : score >= 40 ? HealthStatus.Warning
                   : HealthStatus.Critical;

        return new HealthScore { Status = status, Score = score, Issues = issues };
    }

    private static void GetPhysicalMemory(out long totalMb, out long availMb)
    {
        var memStatus = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf<MEMORYSTATUSEX>() };
        if (GlobalMemoryStatusEx(ref memStatus))
        {
            totalMb = (long)(memStatus.ullTotalPhys / (1024 * 1024));
            availMb = (long)(memStatus.ullAvailPhys / (1024 * 1024));
        }
        else
        {
            totalMb = 0;
            availMb = 0;
        }
    }

    public void Dispose() => _cpuCounter?.Dispose();

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX lpBuffer);

    [StructLayout(LayoutKind.Sequential)]
    private struct MEMORYSTATUSEX
    {
        public uint dwLength;
        public uint dwMemoryLoad;
        public ulong ullTotalPhys;
        public ulong ullAvailPhys;
        public ulong ullTotalPageFile;
        public ulong ullAvailPageFile;
        public ulong ullTotalVirtual;
        public ulong ullAvailVirtual;
        public ulong ullAvailExtendedVirtual;
    }
}
