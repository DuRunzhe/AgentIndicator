class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.50-alpha.3"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.3/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "b023e78c09c63b10f107acd59ac999b11ce977ce01b04ae381f2245f17692f0e"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.3/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "28dfa6c66b1cfd4d0baa0987658c1551e23fd99396ca8e2d1af00ec8b0d3c116"
    end
  end

  on_linux do
    # The tray backend dlopen()s libayatana-appindicator at runtime, so the
    # library has to come from the formula rather than from the host distro.
    depends_on "libayatana-appindicator"
    # Runtime helpers that degrade gracefully when missing: xdotool gives
    # precise X11 terminal focus, zstd reads DeepSeek Harness' compressed
    # session logs.
    depends_on "xdotool"
    depends_on "zstd"

    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.3/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "6ecda1173905bbb829da4e28684e0efbbfeeb8e80f2e53f6db43f3dab321b72e"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.3/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "c1b4cd8d5184e3d9d45d2360f2d725b3021ea3ce4208e2b72fdb7fa66bf0c073"
    end
  end

  def install
    bin.install "agent-status-indicator"
  end

  service do
    run [opt_bin/"agent-status-indicator"]
    keep_alive true
    log_path var/"log/agent-status-indicator.log"
    error_log_path var/"log/agent-status-indicator.log"
  end
end
