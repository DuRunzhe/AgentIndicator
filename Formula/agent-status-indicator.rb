class AgentStatusIndicator < Formula
  desc "Native tray monitor for AI coding agents"
  homepage "https://github.com/DuRunzhe/AgentIndicator"
  version "0.2.51"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.51/agent-status-indicator-aarch64-apple-darwin.tar.gz"
      sha256 "1e6e9cc7f8d5f2a646a39496ed4d5528822e7bc0a436a05301c75518638eb8b6"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.51/agent-status-indicator-x86_64-apple-darwin.tar.gz"
      sha256 "3b1599eb0f97ccb2ea3e8ee55da0d577b1cbbc851fa5d29970369cefc70e9560"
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
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.51/agent-status-indicator-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "5d2b0eb0ecc0d38991fe1d495dc5d17cf6f6ff0b8d80ab98d1039d1e9e928865"
    else
      url "https://github.com/DuRunzhe/AgentIndicator/releases/download/v0.2.51/agent-status-indicator-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "b76a6459b6ff79ae0f13097f7a49367822d2e50e37df28e54b775af441469934"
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
