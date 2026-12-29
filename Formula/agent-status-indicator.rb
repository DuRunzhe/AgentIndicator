class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.52-alpha.2"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.2/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "907365f8c1e837b59f5a32a5150b05fbc7634e409bd4ec506345f4b78c7bb702"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.2/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "15aaf00d0e6df7ecfdd99b34ede094efb1aa4bd862a661e6916a519fe288ab22"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.2/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "3b5d3b6e80062f731bfc0be117b888ef971438c997698e9a1cbd09e2b7052dee"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.52-alpha.2/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "ed266b6b0ee4227c52f79b1c5edb45c8fce61c9f8b538b6dd9de1dd47f6cb072"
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
