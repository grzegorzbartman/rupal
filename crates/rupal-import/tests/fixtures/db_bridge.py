#!/usr/bin/env python3
"""A byte pipe between a TCP port and a Unix socket (import_sites.sh standalone).

`scripts/without-drupal.sh` gives its command a network namespace with only a loopback
interface, so the MySQL server of the scratch site (a Docker port on the host's loopback)
is not reachable from inside. A Unix socket file is: the mount namespace still shares the
file system. Two bridges carry the database connection, nothing else:

    db_bridge.py unix <socket file> <host:port>   outside: socket file -> the database port
    db_bridge.py tcp <port> <socket file>         inside: 127.0.0.1:<port> -> socket file

Runs until killed. Only for the database of a scratch copy; the reference site's web server
stays unreachable.
"""
import asyncio
import os
import sys


async def pipe(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, asyncio.CancelledError):
        pass
    finally:
        writer.close()


def handler(connect):
    async def handle(reader, writer):
        try:
            r2, w2 = await connect()
        except OSError:
            writer.close()
            return
        await asyncio.gather(pipe(reader, w2), pipe(r2, writer))

    return handle


async def main():
    mode = sys.argv[1]
    if mode == "unix":
        path, target = sys.argv[2], sys.argv[3]
        host, port = target.rsplit(":", 1)
        if os.path.exists(path):
            os.unlink(path)
        server = await asyncio.start_unix_server(
            handler(lambda: asyncio.open_connection(host, int(port))), path=path
        )
        os.chmod(path, 0o600)
    elif mode == "tcp":
        port, path = int(sys.argv[2]), sys.argv[3]
        server = await asyncio.start_server(
            handler(lambda: asyncio.open_unix_connection(path)), "127.0.0.1", port
        )
    else:
        sys.exit(__doc__)
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    asyncio.run(main())
