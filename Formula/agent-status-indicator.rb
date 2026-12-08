class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.48-alpha.2"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.48-alpha.2/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "8fc8912ab27acf58dca503d196c3e0f82b9230ddc70a998629a325f870111ce7"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.48-alpha.2/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "7cffd60b8be7cf62a162d8a2b634ff7bc2aba0a78f27b10898a74d88f08a6a67"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.48-alpha.2/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "5db542d2c41c58b6b966a9c8f696a6434a0f59ce8fca9b6478661ff733011fdf"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.48-alpha.2/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "58e2d514a7d8a3314f86b150b618b9595e368b8444581dff0b515bf0a0ca8d5a"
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
