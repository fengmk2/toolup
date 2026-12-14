# .github/scripts/homebrew.sh wrote this file for Toolup 0.5.2. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.5.2"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.2/toolup-tui-0.5.2-macos-aarch64.tar.gz"
      sha256 "f0cf3085606424bcac3f41d5ae8f88b9997f85647789c9aa855b4cc0bd686066"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.2/toolup-tui-0.5.2-macos-x86_64.tar.gz"
      sha256 "65d0aa00077658b55bc4dffff6a90c31d63e4dc5a76f9142be5c52a791bcba67"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.2/toolup-tui-0.5.2-linux-aarch64.tar.gz"
      sha256 "5b093f86eaf7ec140ef63a7b50c3f06f6aa4ffc0cea94c7bea2f8f03fb079438"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.5.2/toolup-tui-0.5.2-linux-x86_64.tar.gz"
      sha256 "728060cd0170c30b690c09258eded18dbf80e4151cc7b3e7804c477ae78b7807"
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
