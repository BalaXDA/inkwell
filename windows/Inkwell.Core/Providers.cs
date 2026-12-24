using System.Net;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Inkwell.Core;

public record LlmRequest(string Input, string? System = null, string? PreviousId = null, bool Store = true);

/// <summary>A piece of streamed text, or (with Done) the end of a complete reply.</summary>
public record LlmEvent(string Text, bool Done = false, string? Id = null);

public class ProviderException(string message, int status = 0) : Exception(message)
{
    public int Status { get; } = status;
    public static ProviderException Incomplete() => new("The reply was cut off before it finished. Try again.");
    public static ProviderException Empty() => new("The model returned an empty response. Try again.");

    public static ProviderException Http(int status, string body)
    {
        var message = status switch
        {
            401 or 403 => "That API key isn't valid. Check it in Settings.",
            404 => "That model wasn't found. Check the model in Settings.",
            429 => "Rate limit reached. Wait a moment and try again.",
            >= 500 => "The server is having trouble right now. Try again in a moment.",
            _ => $"Request failed ({status}): {ErrorMessage(body)}"
        };
        return new ProviderException(message, status);
    }

    private static string ErrorMessage(string body)
    {
        try { return JsonNode.Parse(body)!["error"]!["message"]!.GetValue<string>(); }
        catch { return body.Length > 300 ? body[..300] : body; }
    }
}

public interface ILlmProvider
{
    IAsyncEnumerable<LlmEvent> Stream(LlmRequest request, CancellationToken cancel = default);
}

internal static class Http
{
    public static async IAsyncEnumerable<string> Lines(
        HttpClient client, HttpRequestMessage request, [EnumeratorCancellation] CancellationToken cancel)
    {
        HttpResponseMessage response;
        try { response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, cancel); }
        catch (HttpRequestException error) { throw new ProviderException($"Couldn't connect. {error.Message}"); }
        using (response)
        {
            if (!response.IsSuccessStatusCode)
                throw ProviderException.Http((int)response.StatusCode, await response.Content.ReadAsStringAsync(cancel));
            using var reader = new StreamReader(await response.Content.ReadAsStreamAsync(cancel), Encoding.UTF8);
            while (await reader.ReadLineAsync(cancel) is { } line) yield return line;
        }
    }

    public static StringContent Json(object body) =>
        new(JsonSerializer.Serialize(body), Encoding.UTF8, "application/json");

    public static string? Text(JsonNode? node) => node is JsonValue value && value.TryGetValue(out string? text) ? text : null;

    public static JsonNode? Parse(string text)
    {
        try { return JsonNode.Parse(text); }
        catch (JsonException) { return null; }
    }
}

/// <summary>Google's Interactions API, streamed as server-sent events.</summary>
public class GeminiProvider(string apiKey, string model, HttpClient? client = null) : ILlmProvider
{
    private static readonly HttpClient Shared = new() { Timeout = TimeSpan.FromMinutes(3) };
    private const string Base = "https://generativelanguage.googleapis.com/v1beta/";

    public async IAsyncEnumerable<LlmEvent> Stream(LlmRequest request, [EnumeratorCancellation] CancellationToken cancel = default)
    {
        var body = new Dictionary<string, object>
        {
            ["model"] = model, ["input"] = request.Input, ["stream"] = true, ["store"] = request.Store
        };
        if (request.System is not null) body["system_instruction"] = request.System;
        if (request.PreviousId is not null) body["previous_interaction_id"] = request.PreviousId;
        using var message = new HttpRequestMessage(HttpMethod.Post, Base + "interactions?alt=sse") { Content = Http.Json(body) };
        message.Headers.Add("x-goog-api-key", apiKey.Trim());
        message.Headers.Add("Api-Revision", "2026-05-20");

        var data = new StringBuilder();
        var received = false;
        await foreach (var line in Http.Lines(client ?? Shared, message, cancel))
        {
            if (line.StartsWith("data:")) { data.AppendLine(line[5..].TrimStart()); continue; }
            if (line.Length > 0 || data.Length == 0) continue;
            var node = Http.Parse(data.ToString());
            data.Clear();
            var type = Http.Text(node?["event_type"]);
            if (type == "step.delta" && Http.Text(node!["delta"]?["type"]) == "text"
                && Http.Text(node["delta"]?["text"]) is { Length: > 0 } text)
            {
                received = true;
                yield return new LlmEvent(text);
            }
            else if (type is "interaction.failed" or "error")
            {
                throw new ProviderException(Http.Text(node!["interaction"]?["error"]?["message"])
                    ?? Http.Text(node["error"]?["message"]) ?? "Generation failed.");
            }
            else if (type == "interaction.completed")
            {
                if (!received) throw ProviderException.Empty();
                var status = Http.Text(node!["interaction"]?["status"]);
                if (status is not (null or "completed")) throw ProviderException.Incomplete();
                yield return new LlmEvent("", true, Http.Text(node["interaction"]?["id"]));
                yield break;
            }
        }
        throw received ? ProviderException.Incomplete() : ProviderException.Empty();
    }

    /// <summary>Text models available to this key.</summary>
    public static async Task<List<string>> ListModels(string apiKey, HttpClient? client = null)
    {
        var names = new List<string>();
        string? token = null;
        string[] excluded = ["image", "tts", "live", "audio", "embedding", "transcribe", "robotics", "omni", "computer"];
        do
        {
            using var message = new HttpRequestMessage(HttpMethod.Get,
                Base + "models?pageSize=1000" + (token is null ? "" : "&pageToken=" + Uri.EscapeDataString(token)));
            message.Headers.Add("x-goog-api-key", apiKey.Trim());
            using var response = await (client ?? Shared).SendAsync(message);
            var body = await response.Content.ReadAsStringAsync();
            if (!response.IsSuccessStatusCode) throw ProviderException.Http((int)response.StatusCode, body);
            var page = JsonNode.Parse(body)!;
            foreach (var model in page["models"]?.AsArray() ?? [])
            {
                var name = Http.Text(model?["name"])?.Replace("models/", "") ?? "";
                var methods = model?["supportedGenerationMethods"]?.AsArray().Select(Http.Text) ?? [];
                if (name.StartsWith("gemini-") && methods.Contains("generateContent") && !excluded.Any(name.Contains))
                    names.Add(name);
            }
            token = Http.Text(page["nextPageToken"]);
        } while (!string.IsNullOrEmpty(token));
        return names;
    }

    public const string FallbackModel = "gemini-3.5-flash-lite";

    /// <summary>The highest-versioned stable gemini-X.Y-flash-lite.</summary>
    public static string? PickLite(IEnumerable<string> names) => names
        .Select(name => (name, match: System.Text.RegularExpressions.Regex.Match(name, @"^gemini-(\d+(\.\d+)?)-flash-lite$")))
        .Where(item => item.match.Success)
        .OrderByDescending(item => double.Parse(item.match.Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture))
        .Select(item => item.name)
        .FirstOrDefault();
}

/// <summary>A local Ollama server. It keeps no history, so this does, in memory.</summary>
public class OllamaProvider(string model, HttpClient? client = null) : ILlmProvider
{
    private static readonly HttpClient Shared = new() { Timeout = TimeSpan.FromMinutes(5) };
    private const string Base = "http://localhost:11434/api/";
    private readonly Dictionary<string, List<object>> conversations = [];

    public async IAsyncEnumerable<LlmEvent> Stream(LlmRequest request, [EnumeratorCancellation] CancellationToken cancel = default)
    {
        if (model.Length == 0) throw new ProviderException("Choose an Ollama model in Settings.");
        var messages = request.PreviousId is not null && conversations.TryGetValue(request.PreviousId, out var old)
            ? new List<object>(old) : [];
        if (messages.Count == 0 && request.System is not null)
            messages.Add(new { role = "system", content = request.System });
        messages.Add(new { role = "user", content = request.Input });

        using var message = new HttpRequestMessage(HttpMethod.Post, Base + "chat")
        {
            Content = Http.Json(new { model, messages, stream = true })
        };
        var reply = new StringBuilder();
        var done = false;
        await foreach (var line in Http.Lines(client ?? Shared, message, cancel))
        {
            var node = Http.Parse(line);
            if (Http.Text(node?["error"]) is { } error) throw new ProviderException(error);
            if (Http.Text(node?["message"]?["content"]) is { Length: > 0 } text)
            {
                reply.Append(text);
                yield return new LlmEvent(text);
            }
            if (node?["done"]?.GetValue<bool>() == true)
            {
                done = Http.Text(node["done_reason"]) != "length";
                break;
            }
        }
        if (reply.Length == 0) throw ProviderException.Empty();
        if (!done) throw ProviderException.Incomplete();
        string? id = null;
        if (request.Store)
        {
            id = Guid.NewGuid().ToString();
            messages.Add(new { role = "assistant", content = reply.ToString() });
            conversations[id] = messages;
        }
        yield return new LlmEvent("", true, id);
    }

    public static async Task<List<string>> InstalledModels()
    {
        var body = await Shared.GetStringAsync(Base + "tags");
        return JsonNode.Parse(body)!["models"]!.AsArray().Select(model => Http.Text(model?["name"])!).ToList();
    }
}

/// <summary>Retries once with another provider when the model is gone and nothing was received.</summary>
public class FallbackProvider(ILlmProvider primary, Func<Task<ILlmProvider>> recover) : ILlmProvider
{
    public async IAsyncEnumerable<LlmEvent> Stream(LlmRequest request, [EnumeratorCancellation] CancellationToken cancel = default)
    {
        await using var events = primary.Stream(request, cancel).GetAsyncEnumerator(cancel);
        bool has;
        var missing = false;
        try { has = await events.MoveNextAsync(); }
        catch (ProviderException error) when (error.Status == 404) { has = false; missing = true; }
        if (missing)
        {
            await foreach (var item in (await recover()).Stream(request, cancel)) yield return item;
            yield break;
        }
        while (has)
        {
            yield return events.Current;
            has = await events.MoveNextAsync();
        }
    }
}
