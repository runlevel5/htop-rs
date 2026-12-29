class HtopRs < Formula
  desc "Interactive process viewer, a Rust port of htop"
  homepage "https://github.com/runlevel5/htop-rs"
  url "https://github.com/runlevel5/htop-rs/archive/refs/tags/v0.4.0.tar.gz"
  sha256 "dfec48e45212573ee5f1d3126bdb2e4529493235791088eef16eea9645f52178"
  license "GPL-2.0-or-later"
  head "https://github.com/runlevel5/htop-rs.git", branch: "main"

  depends_on "rust" => :build

  def install
    # Only the viewer; the repository also builds developer tools and benchmarks
    system "cargo", "install", "--bin", "htop-rs", *std_cargo_args
  end

  test do
    assert_match "htop #{version}", shell_output("#{bin}/htop-rs --version")
  end
end
