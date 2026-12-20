class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.50-alpha.8"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.8/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "7df703b249a98abfa3bca8c92c2f914289822bb3fcd61e7ae437e2a56c557f11"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.8/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "8bb8ad7fb363fb4b89d2e6e179bd0e970d0d4b70087883a71935ff326767d353"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.8/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "3d23db749d7c3ca78cdf7fef34ae49da35e10ea8d5f071a3b0afe50b06ab5b81"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.8/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "b86f1fe7a61a28ed0583ee5e5c12118714fec10aa5cfc36dcfe336a01c9fa33a"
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
