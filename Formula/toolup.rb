# .github/scripts/homebrew.sh wrote this file for Toolup 0.8.0. Each release replaces it.
class Toolup < Formula
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"
  version "0.8.0"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.8.0/toolup-tui-0.8.0-macos-aarch64.tar.gz"
      sha256 "dcca091cfed17857b35aae1d8bd45e6c1df8aa321cc188020a0fd6d045335279"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.8.0/toolup-tui-0.8.0-macos-x86_64.tar.gz"
      sha256 "c8babd6448b835c01c161a665399efb819bc2c831f43591be304535280195c72"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fengmk2/toolup/releases/download/v0.8.0/toolup-tui-0.8.0-linux-aarch64.tar.gz"
      sha256 "315212720686453bf0db3e215ca9f143cb11592d88976debd90ca628cffdab98"
    end
    on_intel do
      url "https://github.com/fengmk2/toolup/releases/download/v0.8.0/toolup-tui-0.8.0-linux-x86_64.tar.gz"
      sha256 "935041b66f36e209133d5ea89f93a57b90057686e89f8a9babe3c2146fa53c6e"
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
