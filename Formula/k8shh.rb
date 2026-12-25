class K8shh < Formula
  desc "Interactive Kubernetes secret editor with diff, backups, and import/export"
  homepage "https://github.com/qw3r/k8shh"
  version "3.4.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/qw3r/k8shh/releases/download/v3.4.0/k8shh-3.4.0-aarch64-apple-darwin.tar.gz"
      sha256 "e3e262933c2027fc078e8807c7df0f9e6a562ba47be79ed66c9cc95f48b0bb92"
    end
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.4.0/k8shh-3.4.0-x86_64-apple-darwin.tar.gz"
      sha256 "88d3bb4374c45a5b6d8a482dc8f30443677b29a96181e9868b243f809ca74892"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.4.0/k8shh-3.4.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "6d334f405141a34a34e47a0ca0628dd8723e5f6d4d4c2f32fe51d64e65015e36"
    end
  end

  def install
    bin.install "k8shh"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/k8shh --version")
  end
end
