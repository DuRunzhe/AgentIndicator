class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.52-alpha.1"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.1/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "9b1da99c174148fb3fd491131c199b8c8de1c9669a79bf89114c84a236dadac5"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.1/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "55dcbe273037e0f31ba26a818c95be1d6966a94fbaab94be91d8d300f6cf4f31"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.1/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "78557ebf9b717f56509e69f2ce8a0d770d59c01eeca4b9079545ea5a859d3c1b"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.1/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "958fe5c3ce07d98cd0cefdf67934d0bfd32327b50685249571a2d12a4e82f07e"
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
