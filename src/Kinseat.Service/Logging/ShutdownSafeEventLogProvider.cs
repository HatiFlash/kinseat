using System.ComponentModel;

namespace MultiSeat.Service.Logging;

/// <summary>
/// Keeps Event Log failures from escaping unrelated shutdown work after Windows tears down RPC.
/// Other logging errors (and failures outside shutdown) still propagate.
/// </summary>
[ProviderAlias("EventLog")]
public sealed class ShutdownSafeEventLogProvider : ILoggerProvider
{
    private readonly Lazy<ILoggerProvider> _inner;
    private volatile bool _stopping;

    public ShutdownSafeEventLogProvider(ILoggerProvider inner) : this(() => inner) { }

    public ShutdownSafeEventLogProvider(Func<ILoggerProvider> createProvider) =>
        _inner = new Lazy<ILoggerProvider>(createProvider);

    public void BeginShutdown() => _stopping = true;

    // LoggerFactory creates category loggers before ServiceBase.Run. Do not initialize
    // EventLog (and its RPC/registry access) on the service startup path.
    public ILogger CreateLogger(string categoryName) =>
        new ShutdownSafeLogger(this, new Lazy<ILogger>(() => _inner.Value.CreateLogger(categoryName)));

    public void Dispose()
    {
        if (_inner.IsValueCreated)
            _inner.Value.Dispose();
    }

    private sealed class ShutdownSafeLogger : ILogger
    {
        private readonly ShutdownSafeEventLogProvider _owner;
        private readonly Lazy<ILogger> _inner;

        public ShutdownSafeLogger(ShutdownSafeEventLogProvider owner, Lazy<ILogger> inner)
        {
            _owner = owner;
            _inner = inner;
        }

        public IDisposable? BeginScope<TState>(TState state) where TState : notnull =>
            _inner.Value.BeginScope(state);

        public bool IsEnabled(LogLevel logLevel) => _inner.Value.IsEnabled(logLevel);

        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state,
            Exception? exception, Func<TState, Exception?, string> formatter)
        {
            try { _inner.Value.Log(logLevel, eventId, state, exception, formatter); }
            catch (Win32Exception ex) when (_owner._stopping && ex.NativeErrorCode is 1717 or 1722)
            {
                // The file provider still receives this entry; only the Event Log sink failed.
            }
            catch (InvalidOperationException ex) when (_owner._stopping &&
                ex.InnerException is Win32Exception { NativeErrorCode: 1717 or 1722 })
            {
                // EventLog.WriteEntry wraps some RPC failures in InvalidOperationException.
            }
        }
    }
}
