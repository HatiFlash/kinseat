using System.ComponentModel;
using Microsoft.Extensions.Logging.Provider;

namespace MultiSeat.Service.Logging;

/// <summary>
/// Keeps Event Log failures from escaping unrelated shutdown work after Windows tears down RPC.
/// Other logging errors (and failures outside shutdown) still propagate.
/// </summary>
[ProviderAlias("EventLog")]
internal sealed class ShutdownSafeEventLogProvider : ILoggerProvider
{
    private readonly ILoggerProvider _inner;
    private volatile bool _stopping;

    public ShutdownSafeEventLogProvider(ILoggerProvider inner) => _inner = inner;

    public void BeginShutdown() => _stopping = true;

    public ILogger CreateLogger(string categoryName) => new ShutdownSafeLogger(this, _inner.CreateLogger(categoryName));

    public void Dispose() => _inner.Dispose();

    private sealed class ShutdownSafeLogger : ILogger
    {
        private readonly ShutdownSafeEventLogProvider _owner;
        private readonly ILogger _inner;

        public ShutdownSafeLogger(ShutdownSafeEventLogProvider owner, ILogger inner)
        {
            _owner = owner;
            _inner = inner;
        }

        public IDisposable? BeginScope<TState>(TState state) where TState : notnull => _inner.BeginScope(state);

        public bool IsEnabled(LogLevel logLevel) => _inner.IsEnabled(logLevel);

        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state,
            Exception? exception, Func<TState, Exception?, string> formatter)
        {
            try { _inner.Log(logLevel, eventId, state, exception, formatter); }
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
