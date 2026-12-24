class K8shh < Formula
  desc "Interactive Kubernetes secret editor with diff, backups, and import/export"
  homepage "https://github.com/qw3r/k8shh"
  version "3.2.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/qw3r/k8shh/releases/download/v3.2.0/k8shh-3.2.0-aarch64-apple-darwin.tar.gz"
      sha256 "730eb597754c23dca1ae11ea43b592c27eded349bd4a647315a1fddf7cc71b23"
    end
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.2.0/k8shh-3.2.0-x86_64-apple-darwin.tar.gz"
      sha256 "a50c99ac77c02621f28d764f5f939b2b20c85efa7ede18eada3cc2fe978776eb"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/qw3r/k8shh/releases/download/v3.2.0/k8shh-3.2.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "6302f524e6c01bbe2b051d5e702434cb8e8b148a878181f5e7f5cb91428ec560"
    end
  end

  def install
    bin.install "k8shh"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/k8shh --version")
  end
end
