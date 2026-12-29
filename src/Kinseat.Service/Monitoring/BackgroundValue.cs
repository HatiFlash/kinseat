namespace MultiSeat.Service.Monitoring;

/// <summary>
/// A reading that is slow to take: <see cref="Get"/> returns the last one at once and, when it is
/// older than the interval, has the next one taken in the background, one at a time.
/// </summary>
internal sealed class BackgroundValue<T>(Func<T?> read, TimeSpan interval) where T : class
{
    private volatile T? _last;
    private long _nextAt = long.MinValue;
    private int _reading;

    public T? Get()
    {
        if (Environment.TickCount64 >= Interlocked.Read(ref _nextAt)
            && Interlocked.CompareExchange(ref _reading, 1, 0) == 0)
        {
            _ = Task.Run(() =>
            {
                try { _last = read(); }
                catch { /* keep the last reading */ }
                finally
                {
                    Interlocked.Exchange(ref _nextAt, Environment.TickCount64 + (long)interval.TotalMilliseconds);
                    Interlocked.Exchange(ref _reading, 0);
                }
            });
        }
        return _last;
    }
}
