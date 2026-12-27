# .github/scripts/homebrew.sh wrote this file for Toolup 0.10.1. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.10.1"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.1/toolup-tui-0.10.1-macos-aarch64.tar.gz"
      sha256 "e2b90bba6352f1812f79a0847356e236ffdf8f4cc3ce716e9d1918851db1d6dd"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.1/toolup-tui-0.10.1-macos-x86_64.tar.gz"
      sha256 "10c7221d31fec3cec605aa6be86b4a5628400dee7b3ccc963acbee6d43023bb8"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.1/toolup-tui-0.10.1-linux-aarch64.tar.gz"
      sha256 "a557f69821a03ed78a051473eb8518c0b0a3e69786774d40a25a8ab02ea7c6df"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.10.1/toolup-tui-0.10.1-linux-x86_64.tar.gz"
      sha256 "49b0e8b5acc47808e4996e8a42b720c594325c40a1d540e2af4c0822aa7e5104"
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
