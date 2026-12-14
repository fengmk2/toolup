# .github/scripts/homebrew.sh wrote this file for Toolup 0.6.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.6.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.6.0/toolup-tui-0.6.0-macos-aarch64.tar.gz"
      sha256 "e9aaf3ecac7af1e61f650751bdba54aeafae689a317e31d3da7935cb2c0f93a0"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.6.0/toolup-tui-0.6.0-macos-x86_64.tar.gz"
      sha256 "afa6e8c113ddb06bc2f11b2f8ec84f2480f8b1364be276881bc192aaacc68ad8"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.6.0/toolup-tui-0.6.0-linux-aarch64.tar.gz"
      sha256 "3f6bfd9b5283a9f3f3d5df9f7b59b36fb7dd56f973dc521d80c9d20f0186c9dd"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.6.0/toolup-tui-0.6.0-linux-x86_64.tar.gz"
      sha256 "e5ee794d6b69ddc3228b5fdac4d5f44befd698f0e1299615d67452650f3c7187"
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
