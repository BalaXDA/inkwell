import SwiftUI
import InkwellCore

/// Callbacks from the action panel UI to its controller.
struct ActionPanelCallbacks {
    var onAction: (WritingAction) -> Void
    var onCustomInstruction: (String) -> Void
    var onReplace: () -> Void
    var onCopy: () -> Void
    var onRetry: () -> Void
    var onStop: () -> Void
    var onRefine: () -> Void
    var onExplain: () -> Void
    var onClose: () -> Void
    var onOpenSettings: () -> Void
}

/// The floating panel shown after pressing the shortcut with text selected.
struct ActionPanelView: View {
    let state: ActionPanelState
    let callbacks: ActionPanelCallbacks

    @LocalState private var customText: String = ""
    @FocusState private var inputFocused: Bool

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(.regularMaterial)
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(Color.primary.opacity(0.09), lineWidth: 1)
            content
        }
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .frame(width: 480)
    }

    @ViewBuilder
    private var content: some View {
        switch state.phase {
        case .choosing:
            choosingView
        case .streaming, .done, .failed:
            resultView
        }
    }

    // MARK: - Choosing

    private var choosingView: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Image(systemName: "highlighter")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(.secondary)
                Text(state.selectionSnippet)
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            ScrollView(.vertical, showsIndicators: false) {
                FlowLayout(spacing: 6, lineSpacing: 6) {
                    ForEach(state.actions) { action in
                        chip(for: action)
                    }
                }
                .padding(.vertical, 1)
            }
            .frame(maxHeight: 126)
            .fixedSize(horizontal: false, vertical: true)

            HStack(spacing: 8) {
                customField
                Menu {
                    ForEach(Translation.languages, id: \.self) { language in
                        Button(language) { callbacks.onAction(Translation.action(to: language)) }
                    }
                } label: {
                    Image(systemName: "globe")
                }
                .fixedSize()
                .help("Translate to another language")
            }
        }
        .padding(14)
    }

    private func chip(for action: WritingAction) -> some View {
        Button {
            callbacks.onAction(action)
        } label: {
            HStack(spacing: 5) {
                Image(systemName: action.symbol)
                    .font(.system(size: 10.5, weight: .semibold))
                Text(action.name)
                    .font(.system(size: 12.5, weight: .medium))
                    .lineLimit(1)
            }
            .padding(.horizontal, 10)
            .frame(height: 28)
            .foregroundStyle(chipForeground(for: action))
            .background(Capsule().fill(chipBackground(for: action)))
            .overlay(Capsule().strokeBorder(chipBorder(for: action), lineWidth: 0.75))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help(helpText(for: action))
    }

    private func chipForeground(for action: WritingAction) -> Color {
        if !action.isBuiltIn { return .accentColor }
        return .primary
    }

    private func chipBackground(for action: WritingAction) -> Color {
        if !action.isBuiltIn { return Color.accentColor.opacity(0.07) }
        switch action.kind {
        case .inline: return Color.accentColor.opacity(0.16)
        case .summary: return Color.primary.opacity(0.07)
        }
    }

    private func chipBorder(for action: WritingAction) -> Color {
        if !action.isBuiltIn { return Color.accentColor.opacity(0.35) }
        switch action.kind {
        case .inline: return Color.accentColor.opacity(0.22)
        case .summary: return Color.primary.opacity(0.08)
        }
    }

    private func helpText(for action: WritingAction) -> String {
        switch action.kind {
        case .inline:
            return "\(action.name) — replaces your selection. \(action.instruction)"
        case .summary:
            return "\(action.name) — opens a summary window with follow-up chat. \(action.instruction)"
        }
    }

    private var customField: some View {
        HStack(spacing: 6) {
            Image(systemName: "sparkles")
                .font(.system(size: 11.5))
                .foregroundStyle(.secondary)
            TextField("Tell AI what to change…", text: $customText)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .focused($inputFocused)
                .onSubmit { submitCustom() }
            if !customText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Button {
                    submitCustom()
                } label: {
                    Image(systemName: "arrow.up.circle.fill")
                        .font(.system(size: 16))
                        .foregroundStyle(Color.accentColor)
                }
                .buttonStyle(.plain)
                .help("Apply instruction (↩)")
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 34)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color.primary.opacity(0.06))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Color.primary.opacity(0.08), lineWidth: 0.5)
        )
        .onAppear {
            DispatchQueue.main.async {
                inputFocused = true
            }
        }
    }

    private func submitCustom() {
        let trimmed = customText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        customText = ""
        callbacks.onCustomInstruction(trimmed)
    }

    // MARK: - Result

    private var resultView: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 7) {
                if let action = state.activeAction {
                    Image(systemName: action.symbol)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Color.accentColor)
                    Text(action.name)
                        .font(.system(size: 13, weight: .semibold))
                        .lineLimit(1)
                }
                Spacer(minLength: 8)
                if state.phase == .streaming {
                    HStack(spacing: 6) {
                        ProgressView()
                            .controlSize(.small)
                            .scaleEffect(0.7)
                        Text("Writing…")
                            .font(.system(size: 11.5))
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .frame(height: 18)

            ScrollView(.vertical) {
                Group {
                    switch state.phase {
                    case .failed(let message, let needsSettings):
                        failureView(message: message, needsSettings: needsSettings)
                    default:
                        if state.phase == .done, state.options.count > 1 {
                            optionsList
                        } else if state.resultText.isEmpty {
                            Text(state.phase == .streaming ? "Waiting for a reply…" : "Nothing to show.")
                                .font(.system(size: 13))
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        } else {
                            resultText
                                .font(.system(size: 13.5))
                                .lineSpacing(3)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                .padding(.vertical, 2)
            }
            .frame(height: 232)

            if state.phase == .done {
                refineField
            }

            footer
        }
        .padding(14)
    }

    private var optionsList: some View {
        VStack(spacing: 8) {
            ForEach(Array(state.options.enumerated()), id: \.offset) { index, option in
                Button {
                    state.selectedOption = index
                } label: {
                    Text(option)
                        .font(.system(size: 13))
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(9)
                        .background(RoundedRectangle(cornerRadius: 9).fill(
                            state.selectedOption == index ? Color.accentColor.opacity(0.16) : Color.primary.opacity(0.05)))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var resultText: Text {
        guard state.phase == .done, state.showChanges else { return Text(state.resultText) }
        var output = AttributedString()
        for segment in TextDiff.segments(from: state.selection, to: state.resultText) {
            var part = AttributedString(segment.text)
            switch segment.kind {
            case .same:
                break
            case .removed:
                part.strikethroughStyle = .single
                part.foregroundColor = .red
                part.backgroundColor = .red.opacity(0.1)
            case .added:
                part.foregroundColor = .green
                part.backgroundColor = .green.opacity(0.14)
            }
            output += part
        }
        return Text(output)
    }

    private var refineField: some View {
        @Bindable var state = state
        return TextField("Refine: shorter, less formal…", text: $state.refineText)
            .textFieldStyle(.roundedBorder)
            .onSubmit { callbacks.onRefine() }
    }

    private func failureView(message: String, needsSettings: Bool) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 12))
                    .foregroundStyle(.orange)
                Text(message)
                    .font(.system(size: 13))
                    .foregroundStyle(.primary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color.orange.opacity(0.12)))
            if needsSettings {
                Button("Open Settings") { callbacks.onOpenSettings() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
            }
        }
    }

    @ViewBuilder
    private var footer: some View {
        HStack(spacing: 8) {
            switch state.phase {
            case .streaming:
                Button("Stop") { callbacks.onStop() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Spacer()
                Text("Esc to cancel")
                    .font(.system(size: 11))
                    .foregroundStyle(.tertiary)
            case .done:
                Button { callbacks.onCopy() } label: {
                    Label("Copy", systemImage: "doc.on.doc")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                Button { callbacks.onRetry() } label: {
                    Label("Retry", systemImage: "arrow.clockwise")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                if state.options.count < 2 {
                    Button(state.showChanges ? "Hide Changes" : "Changes") {
                        state.showChanges.toggle()
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
                Button("Explain") { callbacks.onExplain() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Spacer()
                Button("Close") { callbacks.onClose() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .help("Close (Esc)")
                Button { callbacks.onReplace() } label: {
                    HStack(spacing: 5) {
                        Text("Replace")
                        Image(systemName: "return")
                            .font(.system(size: 10, weight: .semibold))
                            .opacity(0.8)
                    }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .help("Replace your selection (↩)")
            case .failed:
                Button("Close") { callbacks.onClose() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Spacer()
                Button { callbacks.onRetry() } label: {
                    Label("Retry", systemImage: "arrow.clockwise")
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            case .choosing:
                EmptyView()
            }
        }
        .frame(height: 30)
    }
}
