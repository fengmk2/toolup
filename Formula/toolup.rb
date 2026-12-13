# .github/scripts/homebrew.sh wrote this file for Toolup 0.5.1. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.5.1"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.1/toolup-tui-0.5.1-macos-aarch64.tar.gz"
      sha256 "3e73009fbb3ca72a3224ee2a45c4df461f602a6bf7d338cb0bb7d43e99f49db5"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.1/toolup-tui-0.5.1-macos-x86_64.tar.gz"
      sha256 "0bacad612a821e5e97e7492feb881d9d3db4262bea3e076e00f29eadbd467864"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.1/toolup-tui-0.5.1-linux-aarch64.tar.gz"
      sha256 "9c3d58bdbd448afafd94272a9925881a6c8ef7c05a7273d1268ea15f449edf04"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.1/toolup-tui-0.5.1-linux-x86_64.tar.gz"
      sha256 "42a662ac00688587f81a35ba5eea3faf9f7f0820d5adb8d2091981efec5b418a"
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
