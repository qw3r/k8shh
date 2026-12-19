class K8shh < Formula
  desc "Interactive Kubernetes secret editor (Ratatui TUI)"
  homepage "https://github.com/qw3r/k8shh"
  version "3.1.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/qw3r/k8shh/releases/download/v3.1.0/k8shh-3.1.0-aarch64-apple-darwin.tar.gz"
      sha256 "33482e2d3a01700f4c89c3abea769e77caea004e1e501de066aaff8eb6b97379"
    end
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.1.0/k8shh-3.1.0-x86_64-apple-darwin.tar.gz"
      sha256 "aeb4000ba41e10bc5c462a54be9673daec2d28402c5023967607a175d974b253"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.1.0/k8shh-3.1.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "c4656557446f6f77f7753890593f012fc843ccab9664c4ab95240d9acc54324a"
    end
  end

  def install
    bin.install "k8shh"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/k8shh --version")
  end
end
