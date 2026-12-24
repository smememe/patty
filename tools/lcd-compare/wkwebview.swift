// Draws the samples in WKWebView, the page engine of Patty on macOS: `swift wkwebview.swift <url of page.html> <out.json>`.
import AppKit
import WebKit

let args = CommandLine.arguments
guard args.count == 3, let url = URL(string: args[1]) else { fatalError("usage: swift wkwebview.swift <url> <out.json>") }
let out = URL(fileURLWithPath: args[2])

final class Shooter: NSObject, WKNavigationDelegate {
  let url: URL, out: URL
  init(url: URL, out: URL) { self.url = url; self.out = out }
  let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
  let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 400), styleMask: [.borderless], backing: .buffered, defer: false)
  func start() {
    window.contentView = view
    view.navigationDelegate = self
    view.load(URLRequest(url: url))
  }
  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    Task { @MainActor in
      do {
        for _ in 0..<100 {
          if (try? await webView.evaluateJavaScript("window.ready === true")) as? Bool == true { break }
          try await Task.sleep(nanoseconds: 100_000_000)
        }
        let got = try await webView.callAsyncJavaScript("return JSON.stringify(await window.shoot())", contentWorld: .page)
        try (got as? String ?? "").write(to: self.out, atomically: true, encoding: .utf8)
        exit(0)
      } catch {
        FileHandle.standardError.write("failed: \(error)\n".data(using: .utf8)!)
        exit(1)
      }
    }
  }
  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    FileHandle.standardError.write("failed to load: \(error)\n".data(using: .utf8)!)
    exit(1)
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let shooter = Shooter(url: url, out: out)
shooter.start()
DispatchQueue.main.asyncAfter(deadline: .now() + 60) { FileHandle.standardError.write("timed out\n".data(using: .utf8)!); exit(1) }
app.run()
