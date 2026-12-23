# .github/scripts/homebrew.sh wrote this file for Toolup 0.9.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.9.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.0/toolup-tui-0.9.0-macos-aarch64.tar.gz"
      sha256 "e109d7026d5aa4e841fe5ba1eed2aade82f57c95ebfce024574d93f87130dbc7"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.0/toolup-tui-0.9.0-macos-x86_64.tar.gz"
      sha256 "52176e00ead664dc75059b9414e5f9f02b4c1508f6e50407502add1ed1145a31"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.0/toolup-tui-0.9.0-linux-aarch64.tar.gz"
      sha256 "349489c25e93afd84cd332a75b51be3a587cb10cb7c237184274b6729d419249"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.9.0/toolup-tui-0.9.0-linux-x86_64.tar.gz"
      sha256 "6053c3537669f3ae62652a90fa619ecb0464883c7637179c5b0adb6730a23216"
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
