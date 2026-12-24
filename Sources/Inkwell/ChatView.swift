import AppKit
import InkwellCore
import SwiftUI

/// Transcript and input used for both Quick Chat and summaries.
struct ChatView: View {
    let session: ChatSession

    @LocalState private var draft = ""
    @FocusState private var inputFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        if session.messages.isEmpty {
                            Text("Ask anything. This conversation is forgotten when you close the window.")
                                .foregroundStyle(.secondary)
                        }
                        ForEach(session.messages) { message in
                            row(message)
                        }
                        Color.clear.frame(height: 1).id("bottom")
                    }
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .onChange(of: session.messages.last?.text) {
                    proxy.scrollTo("bottom", anchor: .bottom)
                }
            }
            Divider()
            HStack(spacing: 8) {
                TextField("Message…", text: $draft, axis: .vertical)
                    .textFieldStyle(.roundedBorder)
                    .lineLimit(1...5)
                    .focused($inputFocused)
                    .onSubmit(send)
                if session.isGenerating {
                    Button("Stop") { session.cancel() }
                } else {
                    Button("Send", action: send)
                        .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .padding(10)
        }
        .frame(minWidth: 380, minHeight: 320)
        .onAppear { inputFocused = true }
    }

    @ViewBuilder
    private func row(_ message: ChatMessage) -> some View {
        if message.role == .user {
            Text(message.text)
                .textSelection(.enabled)
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 10).fill(Color.accentColor.opacity(0.15)))
                .frame(maxWidth: .infinity, alignment: .trailing)
        } else {
            VStack(alignment: .leading, spacing: 6) {
                if !message.text.isEmpty {
                    MarkdownView(text: message.text)
                }
                if message.isStreaming {
                    ProgressView().controlSize(.small)
                }
                if let error = message.errorMessage {
                    Label(error, systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                    if message.id == session.messages.last?.id {
                        Button("Retry") { session.retryLast() }
                    }
                } else if !message.isStreaming {
                    Button {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(message.text, forType: .string)
                    } label: {
                        Label("Copy", systemImage: "doc.on.doc")
                    }
                    .buttonStyle(.borderless)
                    .font(.caption)
                }
            }
        }
    }

    private func send() {
        guard !session.isGenerating else { return }
        session.send(draft)
        draft = ""
    }
}
