using Microsoft.Win32;

namespace MultiSeat.Service.Accounts;

/// <summary>
/// Keeps seat accounts off the Windows sign-in screen. Nobody signs in to a seat by hand: listing it
/// there only stands between the owner of the PC and their own session. The account still works for
/// the seat itself, which signs in by name.
/// </summary>
internal static class LogonScreen
{
    private const string UserList =
        @"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList";

    /// <summary>A value already there is the administrator's choice (1 = show) and is left alone.</summary>
    internal static bool Hide(string username, RegistryKey? root = null)
    {
        using var key = (root ?? Registry.LocalMachine).CreateSubKey(UserList, writable: true);
        if (key.GetValue(username) is not null) return false;
        key.SetValue(username, 0, RegistryValueKind.DWord);
        return true;
    }

    /// <summary>Forget a deleted account, so a person's account of the same name is not hidden later.</summary>
    internal static void Forget(string username, RegistryKey? root = null)
    {
        using var key = (root ?? Registry.LocalMachine).OpenSubKey(UserList, writable: true);
        if (key?.GetValue(username) is 0) key.DeleteValue(username, throwOnMissingValue: false);
    }
}
