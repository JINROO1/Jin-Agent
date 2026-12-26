class Jin < Formula
  desc "Autonomous pure-Rust coding agent with Neo-Terminal TUI"
  homepage "https://github.com/JINROO1/Jin-Agent"
  version "0.91.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/JINROO1/Jin-Agent/releases/download/v#{version}/jin-v#{version}-aarch64-apple-darwin.tar.gz"
    else
      url "https://github.com/JINROO1/Jin-Agent/releases/download/v#{version}/jin-v#{version}-x86_64-apple-darwin.tar.gz"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/JINROO1/Jin-Agent/releases/download/v#{version}/jin-v#{version}-aarch64-unknown-linux-gnu.tar.gz"
    else
      url "https://github.com/JINROO1/Jin-Agent/releases/download/v#{version}/jin-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
    end
  end

  def install
    bin.install "jin"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/jin --version")
  end
end
