class HtopRs < Formula
  desc "Interactive process viewer, a Rust port of htop"
  homepage "https://github.com/runlevel5/htop-rs"
  url "https://github.com/runlevel5/htop-rs/archive/refs/tags/v0.3.0.tar.gz"
  sha256 "c7c006d42c0ef41cd5a6030943a329bc0a9598a3219089b1562406a36ede15d6"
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
