class K8shh < Formula
  desc "Interactive Kubernetes secret editor (Ratatui TUI)"
  homepage "https://github.com/qw3r/k8shh"
  version "2.1.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/qw3r/k8shh/releases/download/v2.1.0/k8shh-2.1.0-aarch64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v2.1.0/k8shh-2.1.0-x86_64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v2.1.0/k8shh-2.1.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  def install
    bin.install "k8shh"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/k8shh --version")
  end
end
