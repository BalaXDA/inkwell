using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Interop;

namespace Inkwell;

internal static class Native
{
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] private static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] private static extern bool UnregisterHotKey(IntPtr window, int id);
    [DllImport("user32.dll")] private static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);

    private const int Ctrl = 0x11, Alt = 0x12, Shift = 0x10, LeftWin = 0x5B, RightWin = 0x5C;

    /// <summary>Waits for the shortcut's modifiers to be released, so they don't mix into Ctrl+C.</summary>
    public static async Task ModifiersReleased()
    {
        int[] keys = [Ctrl, Alt, Shift, LeftWin, RightWin];
        for (var i = 0; i < 100 && keys.Any(key => (GetAsyncKeyState(key) & 0x8000) != 0); i++)
            await Task.Delay(20);
    }

    public static void SendCtrl(char letter)
    {
        keybd_event(Ctrl, 0, 0, UIntPtr.Zero);
        keybd_event((byte)letter, 0, 0, UIntPtr.Zero);
        keybd_event((byte)letter, 0, 2, UIntPtr.Zero);
        keybd_event(Ctrl, 0, 2, UIntPtr.Zero);
    }

    public sealed class Hotkeys : IDisposable
    {
        private readonly HwndSource source = new(new HwndSourceParameters("Inkwell hotkeys") { Width = 0, Height = 0, WindowStyle = 0 });
        private readonly Dictionary<int, string> ids = [];
        public event Action<string>? Pressed;

        public Hotkeys() => source.AddHook((IntPtr window, int message, IntPtr wParam, IntPtr lParam, ref bool handled) =>
        {
            if (message == 0x0312 && ids.TryGetValue(wParam.ToInt32(), out var id))
            {
                handled = true;
                Pressed?.Invoke(id);
            }
            return IntPtr.Zero;
        });

        /// <summary>Replaces all shortcuts; returns the ids Windows refused.</summary>
        public HashSet<string> Register(Dictionary<string, Hotkey> hotkeys)
        {
            foreach (var id in ids.Keys) UnregisterHotKey(source.Handle, id);
            ids.Clear();
            var refused = new HashSet<string>();
            var next = 1;
            foreach (var (action, hotkey) in hotkeys)
            {
                const uint noRepeat = 0x4000;
                if (RegisterHotKey(source.Handle, next, hotkey.Modifiers | noRepeat, hotkey.Key)) ids[next] = action;
                else refused.Add(action);
                next++;
            }
            return refused;
        }

        public void Dispose()
        {
            foreach (var id in ids.Keys) UnregisterHotKey(source.Handle, id);
            source.Dispose();
        }
    }

    // MARK: Credential Manager

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Credential
    {
        public uint Flags, Type;
        public string TargetName;
        public string? Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint BlobSize;
        public IntPtr Blob;
        public uint Persist, AttributeCount;
        public IntPtr Attributes;
        public string? TargetAlias, UserName;
    }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredRead(string target, uint type, uint flags, out IntPtr credential);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredWrite(ref Credential credential, uint flags);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
    private static extern bool CredDelete(string target, uint type, uint flags);
    [DllImport("advapi32.dll")] private static extern void CredFree(IntPtr buffer);

    private const string Target = "Inkwell/gemini-api-key";

    public static string ReadKey()
    {
        if (!CredRead(Target, 1, 0, out var pointer)) return "";
        try
        {
            var credential = Marshal.PtrToStructure<Credential>(pointer);
            var bytes = new byte[credential.BlobSize];
            Marshal.Copy(credential.Blob, bytes, 0, bytes.Length);
            return Encoding.UTF8.GetString(bytes);
        }
        finally { CredFree(pointer); }
    }

    public static void SaveKey(string key)
    {
        key = key.Trim();
        if (key.Length == 0) { CredDelete(Target, 1, 0); return; }
        var bytes = Encoding.UTF8.GetBytes(key);
        var blob = Marshal.AllocHGlobal(bytes.Length);
        try
        {
            Marshal.Copy(bytes, 0, blob, bytes.Length);
            var credential = new Credential { Type = 1, TargetName = Target, Blob = blob, BlobSize = (uint)bytes.Length, Persist = 2, UserName = "Inkwell" };
            if (!CredWrite(ref credential, 0)) throw new Win32Exception();
        }
        finally { Marshal.FreeHGlobal(blob); }
    }
}
