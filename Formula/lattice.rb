class Lattice < Formula
  desc "AI-native, Git-compatible Super VCS (lt CLI)"
  homepage "https://github.com/Manojkumar132006/lattice"
  url "https://github.com/Manojkumar132006/lattice/archive/refs/tags/v0.1.1.tar.gz"
  version "0.1.1"
  license any_of: ["MIT", "Apache-2.0"]
  head "https://github.com/Manojkumar132006/lattice.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/lt-cli")
  end

  test do
    assert_match "lt", shell_output("#{bin}/lt --version")
    system "#{bin}/lt", "init", testpath
    assert_predicate testpath/".lt", :exist?
  end
end
