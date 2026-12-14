class Lattice < Formula
  desc "AI-native, Git-compatible Super VCS (lt CLI)"
  homepage "https://github.com/Manojkumar132006/lattice"
  version "0.3.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "2d9753e348620f53a8c6426a5a218f18665d924afb0312cd5d5e9ec62efd7189"
    end
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "af8fcbefbae083d16b9f954da0b4b4ec95b1b34fbfc8d59ba741723199e84920"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "bad94b19f81624d64a9856f9ab9d3257393475700d671698cf2802d37cf1ec97"
    end
  end

  def install
    bin.install "lt"
  end

  test do
    assert_match "lt", shell_output("#{bin}/lt --version")
    system "#{bin}/lt", "init", testpath
    assert_predicate testpath/".lt", :exist?
  end
end
