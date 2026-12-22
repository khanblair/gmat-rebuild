import socket
import time


def blocked_reader_case(start, wait_ready, send, frame, finish, pause):
    name = "blocked-pause-stop" if pause else "blocked-stop"
    sock, process, _ = start("target-plot.script", name)
    try:
        wait_ready(sock)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        send(sock, "run")
        time.sleep(10)
        if pause:
            send(sock, "pause")
            time.sleep(0.2)
        send(sock, "stop")
        sock.settimeout(10)
        solver = []
        end = None
        points = 0
        paused = False
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError(name + " closed before end")
            if message[0] == 4 and message[1].get("state") == "paused":
                paused = True
            if message[0] == 5:
                solver.append(message[1])
            elif message[0] == 8:
                points += len(message[1]["points"])
            elif message[0] == 6:
                end = message[1]
        if pause and not paused:
            raise RuntimeError(name + " lost paused state")
        if not solver or solver[0].get("name") != "DC":
            raise RuntimeError(name + " lost solver result: " + repr(solver))
        if end.get("status") != "stopped":
            raise RuntimeError(name + " did not stop: " + repr(end))
        if end.get("plot_points_dropped", 0) <= 0:
            raise RuntimeError(name + " did not count dropped points: " + repr(end))
        print("%s: %d received, %d dropped" %
              (name, points, end["plot_points_dropped"]))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def silent_caller_case(start, wait_ready, send):
    sock, process, _ = start("target-plot.script", "silent-caller")
    try:
        wait_ready(sock)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        send(sock, "run")
        time.sleep(2)
        send(sock, "stop")
        try:
            code = process.wait(timeout=8)
        except TimeoutError as error:
            raise RuntimeError("silent caller kept host alive") from error
        if code != 0:
            raise RuntimeError("silent caller host exited with " + str(code))
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()
