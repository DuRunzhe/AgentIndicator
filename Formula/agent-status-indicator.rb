class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.50-alpha.7"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.7/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "fd68feb84b26ba714c9955e8d6e02df0930872773565a402df1fbdd28aa4976a"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.7/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "dc98efc85cd125ed204ba372e17f160b6f57458aed4fef74c9d955b1491fe966"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.7/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "022f0a48e8fb8447c3af0ea5be3e1b1622889bbc6933208cf4d374aa259a3160"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.50-alpha.7/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "8c7da606e45e4c7093985cc4b008b047fa69b500d6e3bb9fa33ed6c2e07adc5b"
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
