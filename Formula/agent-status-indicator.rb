class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.49"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.49/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "3c41788014b3f80c284d5566708c07da30a7c83c0ae6fdc627452f6c15ce02a2"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.49/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "b6b02c51ffb8d5b38c3591412ca88e7a84a741e219c09e226dd2c280d0e49f4c"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.49/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "e310102813f835d4afeb261d45ac0e8ac020410732093943a75a8179b5f29c44"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.49/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "f51fdd44c810a489050324ee88492e163862648709a728507474903039e19957"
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
