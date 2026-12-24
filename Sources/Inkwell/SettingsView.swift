import AppKit
import Combine
import InkwellCore
import SwiftUI

struct SettingsView: View {
    @Bindable var model: SettingsModel

    @LocalState private var newName = ""
    @LocalState private var newInstruction = ""
    @LocalState private var newKind = ActionKind.inline
    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    var body: some View {
        TabView(selection: $model.tab) {
            page { general }.tabItem { Label("General", systemImage: "gearshape") }.tag(SettingsTab.general)
            page { actions }.tabItem { Label("Actions", systemImage: "wand.and.stars") }.tag(SettingsTab.actions)
            page { writing }.tabItem { Label("Writing", systemImage: "character.book.closed") }.tag(SettingsTab.writing)
            page { historyList }.tabItem { Label("History", systemImage: "clock") }.tag(SettingsTab.history)
            page { about }.tabItem { Label("About", systemImage: "info.circle") }.tag(SettingsTab.about)
        }
        .padding(.top, 8)
        .frame(width: 520, height: 620)
        .onReceive(timer) { _ in model.refreshPermission() }
        .task {
            await model.loadModels()
            if model.useOllama { await model.loadOllamaModels() }
        }
    }

    private func page<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        Form { content() }.formStyle(.grouped)
    }

    @ViewBuilder
    private var general: some View {
        Section("Accessibility") {
            if model.trusted {
                Label("Permission granted", systemImage: "checkmark.circle.fill")
                    .foregroundStyle(.green)
            } else {
                Text("Inkwell needs Accessibility access to read and replace your selected text.")
                Button("Grant Access…") { model.requestPermission() }
            }
        }
        Section("Provider") {
            Picker("Run models with", selection: $model.useOllama) {
                Text("Google Gemini").tag(false)
                Text("Ollama (on this Mac)").tag(true)
            }
            if model.useOllama {
                Picker("Local model", selection: $model.ollamaModel) {
                    if model.ollamaModels.isEmpty { Text("None").tag(model.ollamaModel) }
                    ForEach(model.ollamaModels, id: \.self) { Text($0).tag($0) }
                }
                HStack {
                    Button("Refresh") { Task { await model.loadOllamaModels() } }
                    Text(model.ollamaStatus).foregroundStyle(.secondary)
                    Spacer()
                    Link("Get Ollama", destination: URL(string: "https://ollama.com/download")!)
                }
            }
        }
        Section("Gemini") {
            SecureField("API key", text: $model.apiKey)
                .onSubmit { model.saveKey() }
            HStack {
                Button("Save Key") { model.saveKey() }
                Text(model.keyStatus).foregroundStyle(.secondary)
                Spacer()
                Link("Get a key", destination: URL(string: "https://aistudio.google.com/apikey")!)
            }
            Picker("Model", selection: $model.modelChoice) {
                Text("Auto (\(model.autoModel))").tag("")
                ForEach(model.models, id: \.self) { Text($0).tag($0) }
                if !model.modelChoice.isEmpty, !model.models.contains(model.modelChoice) {
                    Text(model.modelChoice).tag(model.modelChoice)
                }
            }
            HStack {
                Button("Refresh Models") { Task { await model.loadModels() } }
                Text(model.modelStatus).foregroundStyle(.secondary)
            }
        }
        Section("General") {
            LabeledContent("Open Inkwell") {
                ShortcutRecorder(shortcut: model.shortcut) {
                    model.setShortcut($0, for: SettingsModel.mainShortcutID)
                }
            }
            if !model.shortcutError.isEmpty {
                Text(model.shortcutError).foregroundStyle(.orange)
            }
            Toggle("Launch at login", isOn: Binding(
                get: { model.launchAtLogin },
                set: { model.setLaunchAtLogin($0) }
            ))
        }
    }

    @ViewBuilder
    private var actions: some View {
        Section("Shortcuts") {
            Text("Select text and press a shortcut to run that action directly.")
                .foregroundStyle(.secondary)
            if !model.shortcutError.isEmpty {
                Text(model.shortcutError).foregroundStyle(.orange)
            }
            ForEach(model.shortcutActions) { action in
                LabeledContent(action.name) {
                    HStack {
                        ShortcutRecorder(shortcut: model.actionShortcuts[action.id]) {
                            model.setShortcut($0, for: action.id)
                        }
                        if model.actionShortcuts[action.id] != nil {
                            Button {
                                model.setShortcut(nil, for: action.id)
                            } label: {
                                Image(systemName: "xmark.circle")
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        Section("Custom commands") {
            ForEach(model.commands) { command in
                CommandRow(command: command, onSave: model.update, onDelete: model.remove)
            }
            TextField("Name", text: $newName)
            TextField("Instruction", text: $newInstruction, axis: .vertical)
            Picker("Result", selection: $newKind) {
                Text("Replaces selection").tag(ActionKind.inline)
                Text("Opens in window").tag(ActionKind.summary)
            }
            Button("Add Command") {
                model.addCommand(name: newName, instruction: newInstruction, kind: newKind)
                newName = ""
                newInstruction = ""
            }
            .disabled(newName.isEmpty || newInstruction.isEmpty)
        }
    }

    @ViewBuilder
    private var writing: some View {
        Section("Translate") {
            Picker("Translate to", selection: $model.language) {
                ForEach(Translation.languages, id: \.self) { Text($0).tag($0) }
            }
        }
        Section("Formatting") {
            Toggle("Keep bold, italics and links", isOn: $model.keepFormatting)
        }
        Section("Personal dictionary") {
            TextField("Names and terms, separated by commas", text: $model.dictionaryText, axis: .vertical)
                .lineLimit(3...6)
        }
        Section("Tone per app") {
            ForEach($model.appTones) { $tone in
                HStack {
                    TextField(tone.appName, text: $tone.tone, prompt: Text("e.g. casual and brief"))
                    Button {
                        model.appTones.removeAll { $0.bundleID == tone.bundleID }
                    } label: {
                        Image(systemName: "trash")
                    }
                    .buttonStyle(.borderless)
                }
            }
            Menu("Add a Running App") {
                ForEach(runningApps, id: \.processIdentifier) { app in
                    Button(app.localizedName ?? "App") { model.addTone(for: app) }
                }
            }
        }
    }

    @ViewBuilder
    private var about: some View {
        Section {
            HStack(spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 64, height: 64)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Inkwell").font(.title2.bold())
                    Text("Version \(model.appVersion)").foregroundStyle(.secondary)
                    Text("AI writing help in any app.").foregroundStyle(.secondary)
                }
            }
        }
        Section("Updates") {
            HStack {
                Button("Check for Updates") { Task { await model.checkForUpdates() } }
                Text(model.updateStatus).foregroundStyle(.secondary)
            }
            if let page = model.updatePage {
                Link("Download", destination: page)
            }
            Toggle("Check automatically once a day", isOn: $model.autoUpdateCheck)
        }
        Section("Links") {
            Link("GitHub", destination: URL(string: "https://github.com/\(model.repository)")!)
            Link("Release notes", destination: URL(string: "https://github.com/\(model.repository)/releases")!)
            Link("Report a problem", destination: URL(string: "https://github.com/\(model.repository)/issues/new")!)
        }
        Section("Privacy and license") {
            Text("No telemetry. Text goes to your chosen model only when you ask. The update check asks GitHub for the latest version and sends none of your text.")
            Text("MIT License · © 2026 BalaXDA").foregroundStyle(.secondary)
        }
    }

    private var runningApps: [NSRunningApplication] {
        NSWorkspace.shared.runningApplications
            .filter { $0.activationPolicy == .regular }
            .sorted { ($0.localizedName ?? "") < ($1.localizedName ?? "") }
    }

    @ViewBuilder
    private var historyList: some View {
        Section {
            Toggle("Save recent results on this Mac", isOn: $model.historyEnabled)
            Button("Clear History", role: .destructive) { model.clearHistory() }
                .disabled(model.history.isEmpty)
        }
        Section("Recent") {
            if model.history.isEmpty {
                Text("Nothing saved yet.").foregroundStyle(.secondary)
            }
            ForEach(model.history) { entry in
                HStack(alignment: .top) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("\(entry.action) · \(entry.date.formatted(date: .abbreviated, time: .shortened))")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        Text(entry.result).lineLimit(3)
                    }
                    Spacer()
                    Button("Copy") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(entry.result, forType: .string)
                    }
                }
            }
        }
    }
}

private struct CommandRow: View {
    @LocalState var command: WritingAction
    let onSave: (WritingAction) -> Void
    let onDelete: (WritingAction) -> Void

    var body: some View {
        DisclosureGroup(command.name) {
            TextField("Name", text: $command.name)
            TextField("Instruction", text: $command.instruction, axis: .vertical)
            Picker("Result", selection: $command.kind) {
                Text("Replaces selection").tag(ActionKind.inline)
                Text("Opens in window").tag(ActionKind.summary)
            }
            Button("Delete", role: .destructive) { onDelete(command) }
        }
        .onChange(of: command) { _, new in
            if !new.name.isEmpty, !new.instruction.isEmpty { onSave(new) }
        }
    }
}

/// Click, then press a key combination. Esc cancels.
private struct ShortcutRecorder: View {
    let shortcut: Shortcut?
    let onRecord: (Shortcut) -> Void

    @LocalState private var monitor: Any?

    var body: some View {
        Button(monitor == nil ? (shortcut?.displayString ?? "Set") : "Press keys…") {
            monitor == nil ? start() : stop()
        }
        .onDisappear(perform: stop)
    }

    private func start() {
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            if event.keyCode == 53 {
                stop()
                return nil
            }
            let recorded = Shortcut(
                keyCode: UInt32(event.keyCode),
                modifiers: event.modifierFlags,
                keyLabel: Shortcut.keyLabel(forKeyCode: event.keyCode, characters: event.charactersIgnoringModifiers)
            )
            if recorded.isUsable {
                stop()
                onRecord(recorded)
            }
            return nil
        }
    }

    private func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }
}
