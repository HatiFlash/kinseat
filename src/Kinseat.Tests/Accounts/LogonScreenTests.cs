using Microsoft.Win32;
using MultiSeat.Service.Accounts;
using Xunit;

namespace MultiSeat.Tests.Accounts;

public sealed class LogonScreenTests : IDisposable
{
    private const string UserList =
        @"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList";

    private readonly string _path = $@"Software\KinseatTests\{Guid.NewGuid():N}";
    private readonly RegistryKey _root;

    public LogonScreenTests() => _root = Registry.CurrentUser.CreateSubKey(_path, writable: true);

    public void Dispose()
    {
        _root.Dispose();
        Registry.CurrentUser.DeleteSubKeyTree(_path, throwOnMissingSubKey: false);
    }

    private object? Value(string user)
    {
        using var key = _root.OpenSubKey(UserList);
        return key?.GetValue(user);
    }

    [Fact]
    public void Hide_WritesZeroOnce()
    {
        Assert.True(LogonScreen.Hide("joueur", _root));
        Assert.Equal(0, Value("joueur"));
        Assert.False(LogonScreen.Hide("joueur", _root));
    }

    [Fact]
    public void AnExplicitChoiceIsKept()
    {
        using (var key = _root.CreateSubKey(UserList)) key.SetValue("joueur", 1, RegistryValueKind.DWord);

        Assert.False(LogonScreen.Hide("joueur", _root));
        LogonScreen.Forget("joueur", _root);

        Assert.Equal(1, Value("joueur"));
    }

    [Fact]
    public void Forget_RemovesOnlyThatAccount()
    {
        LogonScreen.Forget("personne", _root);
        LogonScreen.Hide("un", _root);
        LogonScreen.Hide("deux", _root);

        LogonScreen.Forget("un", _root);

        Assert.Null(Value("un"));
        Assert.Equal(0, Value("deux"));
    }
}
