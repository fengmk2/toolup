# .github/scripts/homebrew.sh wrote this file for Toolup 0.11.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.11.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.11.0/toolup-tui-0.11.0-macos-aarch64.tar.gz"
      sha256 "fd8a91f16233cf5c663ffae8bff739e210cee1424ba7e30dd07965b47ee0797d"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.11.0/toolup-tui-0.11.0-macos-x86_64.tar.gz"
      sha256 "45ab83063100ed51975814a1a54c176d7a91d06b31ceb9337db423473e1853fe"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.11.0/toolup-tui-0.11.0-linux-aarch64.tar.gz"
      sha256 "eed983d1761c19699c2518c003eba9b5b17fdd557928452f46f5fde870ce9bca"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.11.0/toolup-tui-0.11.0-linux-x86_64.tar.gz"
      sha256 "64101185a007ef33eb56f17b02b35931de0509850405d7dc6e1da49a4fa83aa6"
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
