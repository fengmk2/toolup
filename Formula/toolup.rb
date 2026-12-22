# .github/scripts/homebrew.sh wrote this file for Toolup 0.7.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.7.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.7.0/toolup-tui-0.7.0-macos-aarch64.tar.gz"
      sha256 "086db0f9268d4c3fbb5c23cf6e95489c312ce8efda25154bd13e9788de5c821b"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.7.0/toolup-tui-0.7.0-macos-x86_64.tar.gz"
      sha256 "a800fe3a284667f9d7b5be436e495074a9a54c677f5c53dbc43cd7c477802835"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.7.0/toolup-tui-0.7.0-linux-aarch64.tar.gz"
      sha256 "e3c443df04fb426d97ae3c2424cda4252e97215728b3e4d4805f13492b621163"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.7.0/toolup-tui-0.7.0-linux-x86_64.tar.gz"
      sha256 "b36037363fa5002496d998d942131175f4a88f07eab2789749ea78ebdc53ec34"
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
