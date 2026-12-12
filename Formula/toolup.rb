# .github/scripts/homebrew.sh wrote this file for Toolup 0.4.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.4.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.4.0/toolup-tui-0.4.0-macos-aarch64.tar.gz"
      sha256 "8a79d6304b706f458c086cc8070ee2d4f9ac681f2cbf0c24dbbead6af2e8ca67"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.4.0/toolup-tui-0.4.0-macos-x86_64.tar.gz"
      sha256 "294dc47b494e608d38062bdf935e4c451d1282467c8ce57504caa256286bf85e"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.4.0/toolup-tui-0.4.0-linux-aarch64.tar.gz"
      sha256 "dc8853a031ed6ffa7de49378e31df437ac7208d746c04dcf998ec4d942dac3fc"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.4.0/toolup-tui-0.4.0-linux-x86_64.tar.gz"
      sha256 "5a15013a2d2aca3fab98d66f63c4c04c361859e604008897cb2b18099d30890e"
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
