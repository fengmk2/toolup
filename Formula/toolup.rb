# .github/scripts/homebrew.sh wrote this file for Toolup 0.5.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.5.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.0/toolup-tui-0.5.0-macos-aarch64.tar.gz"
      sha256 "942c924ecbce39a8f9d0f7224dc1176945dd219e1ac1427436cefa8e531f056b"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.0/toolup-tui-0.5.0-macos-x86_64.tar.gz"
      sha256 "8eeef5cc83795ec0717e682fba5d4b6dc959fd095804b3ed84f690d835c1c6a9"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.0/toolup-tui-0.5.0-linux-aarch64.tar.gz"
      sha256 "7b007a7a2ed6e187a27502b5c80170dd234abdc5218842ca921eb84c30e67ae2"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.0/toolup-tui-0.5.0-linux-x86_64.tar.gz"
      sha256 "55ff8a5221213ef36ebfeb8d1619dadb4b4067be300fea7bd39de1d04edc62af"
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
