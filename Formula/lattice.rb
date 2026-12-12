class Lattice < Formula
  desc "AI-native, Git-compatible Super VCS (lt CLI)"
  homepage "https://github.com/Manojkumar132006/lattice"
  version "0.1.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "37196e7f2c47bcd2e2b94d44cf54f33655f2e12b5cb51e29070ec855d94c7da5"
    end
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "2c7183e27166a0958dfd8c44139b3d630595faa4b7bcc237f9b63a0e48044667"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "01ea9b3d3690c5ebb6e8b61db5118cd10799a32398fc4a46a7866435c4a358b2"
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
