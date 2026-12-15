class Lattice < Formula
  desc "AI-native, Git-compatible Super VCS (lt CLI)"
  homepage "https://github.com/Manojkumar132006/lattice"
  version "0.3.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "b036a7af2c3222ac737e1dbbbe2d77911161f56a3bca2a397aa642290f06509a"
    end
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "8005e4e2728e8e0c3fc5099a2c1e9c3e2ad28421ee7c3de73b6d62a22c7b4b46"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/Manojkumar132006/lattice/releases/download/v#{version}/lattice-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "b57cdee9485c30451ec4aec4133405404664fc62db32e869fddb50db908b80a2"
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
