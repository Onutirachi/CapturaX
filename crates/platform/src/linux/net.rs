//! The live server's socket on Linux (research R6, probe P3).

use std::io;

use socket2::Socket;

/// Nothing to do: a Linux bind already fails with `AddrInUse` beside another socket on the port
/// (no `SO_REUSEADDR` or `SO_REUSEPORT` is set).
pub fn make_exclusive(_socket: &Socket) -> io::Result<()> {
    Ok(())
}
