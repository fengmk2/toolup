# .github/scripts/homebrew.sh wrote this file for Toolup 0.9.1. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.9.1"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.1/toolup-tui-0.9.1-macos-aarch64.tar.gz"
      sha256 "e3755879727ec829062a616cb76d6df048150144c68a8bfcd075b3f433b8656c"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.1/toolup-tui-0.9.1-macos-x86_64.tar.gz"
      sha256 "2f1748255f55606651de3ce92cca0bc419653ed37859d9deb17aa4b8df9bbcb8"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.1/toolup-tui-0.9.1-linux-aarch64.tar.gz"
      sha256 "555745e74994fa023c4c050f6da216dae9ae815f9ef0972ddac44b836d423349"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.1/toolup-tui-0.9.1-linux-x86_64.tar.gz"
      sha256 "6f8a40f6f302424db8e5eb5b504c2d82adbe97c8cfd90c9fa62cfc7e52feb3df"
    end
  end

  def install
    # The executable finds the app's bundle in nsh/ beside it, also when started through a link.
    libexec.install "toolup", "nsh"
    bin.install_symlink libexec/"toolup"
  end

  test do
    require "pty"
    require "io/console"

    # The app runs only in a terminal: start it in one, wait for its first tab, and quit it.
    output = +""
    PTY.spawn(bin/"toolup") do |reader, _writer, pid|
      reader.winsize = [40, 120]
      deadline = Time.now + 60
      until output.include?("Installed") || Time.now > deadline
        begin
          output << reader.read_nonblock(65_536)
        rescue IO::WaitReadable
          reader.wait_readable(0.5)
        rescue Errno::EIO, EOFError
          break
        end
      end
      Process.kill("TERM", pid)
      begin
        loop { output << reader.readpartial(65_536) }
      rescue Errno::EIO, EOFError
        nil
      end
      Process.wait(pid)
      assert_equal 0, $CHILD_STATUS.exitstatus
    end
    assert_includes output, "Installed"
  end
end
