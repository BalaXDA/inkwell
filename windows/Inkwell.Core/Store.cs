using System.Text.Json;

namespace Inkwell.Core;

public record HistoryEntry(DateTime Date, string Action, string Original, string Result);
public record AppTone(string Process, string Tone);
public record Hotkey(uint Modifiers, uint Key);

public class Settings
{
    public string ModelChoice { get; set; } = "";
    public string AutoModel { get; set; } = GeminiProvider.FallbackModel;
    public bool UseOllama { get; set; }
    public string OllamaModel { get; set; } = "";
    public string Language { get; set; } = "English";
    public string Dictionary { get; set; } = "";
    public List<AppTone> Tones { get; set; } = [];
    public List<WritingAction> Commands { get; set; } = [];
    /// <summary>Keyed by action id; "main" opens the panel.</summary>
    public Dictionary<string, Hotkey> Hotkeys { get; set; } = new() { ["main"] = new Hotkey(Mod.Control | Mod.Alt, 0x20) };
    public bool HistoryEnabled { get; set; }
    public bool AutoUpdateCheck { get; set; } = true;
    public DateTime LastUpdateCheck { get; set; }
    public string NotifiedVersion { get; set; } = "";
    public bool KeepFormatting { get; set; } = true;

    [System.Text.Json.Serialization.JsonIgnore]
    public string Model => ModelChoice.Length > 0 ? ModelChoice : AutoModel;

    public List<string> Words() => Dictionary
        .Split([',', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).ToList();
}

/// <summary>Windows RegisterHotKey modifier flags.</summary>
public static class Mod
{
    public const uint Alt = 1, Control = 2, Shift = 4, Win = 8;
}

public static class JsonFile
{
    private static readonly JsonSerializerOptions Options = new() { WriteIndented = true };

    public static T Load<T>(string path) where T : new()
    {
        try { return JsonSerializer.Deserialize<T>(File.ReadAllText(path), Options) ?? new T(); }
        catch (Exception error) when (error is IOException or JsonException or UnauthorizedAccessException) { return new T(); }
    }

    public static void Save<T>(string path, T value)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path + ".tmp", JsonSerializer.Serialize(value, Options));
        File.Move(path + ".tmp", path, true);
    }
}

public static class Versions
{
    public static bool IsNewer(string candidate, string current)
    {
        static Version Parse(string text) =>
            Version.TryParse(text.Trim().TrimStart('v', 'V'), out var v)
                ? new Version(v.Major, v.Minor, Math.Max(v.Build, 0)) : new Version(0, 0, 0);
        return Parse(candidate) > Parse(current);
    }
}
