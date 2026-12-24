import SwiftUI

/// `@State` is a macro in recent SDKs, and its compiler plugin ships only with
/// Xcode. This alias reaches the underlying property wrapper so the app builds
/// with the Command Line Tools.
typealias LocalState = SwiftUI.State
