# .github/scripts/homebrew.sh wrote this file for Toolup 0.10.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.10.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.0/toolup-tui-0.10.0-macos-aarch64.tar.gz"
      sha256 "4718b49ef49cc7bfd5b64c7e7fc7e19335e71f66d68e8b4694310bf3414db80d"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.0/toolup-tui-0.10.0-macos-x86_64.tar.gz"
      sha256 "e5bf16d7d342bba0d9ae0551c5b755305c46f7a9023e3de1238ffd75d7ab21ac"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.0/toolup-tui-0.10.0-linux-aarch64.tar.gz"
      sha256 "f0592478d71c86d28f72eeaed9862d3e1a8e7b7a51787f2f21a0278472bf2a56"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.0/toolup-tui-0.10.0-linux-x86_64.tar.gz"
      sha256 "2c22ff7c486928a080d92e44edada7bf1ec60e9d39b2736128eaeda07a563d29"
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
