class Lattice < Formula
  desc "AI-native, Git-compatible Super VCS (lt CLI)"
  homepage "https://github.com/Manojkumar132006/lattice"
  version "0.2.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "8b9d874b3eacd8ef48653807fdf25cf684a25c0a7ebc7ab5ada8ac77d89ceeab"
    end
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "659f1253db923a832f49d1bd38ac77794386aaa51c2a219405782559e36fbfac"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "70d752611b1d4645d4f34970701d8fff45d78f87fd93035abd153b3638921407"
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
