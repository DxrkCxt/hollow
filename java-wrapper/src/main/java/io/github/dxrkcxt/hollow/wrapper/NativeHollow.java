// SPDX-License-Identifier: GPL-3.0-only

package io.github.dxrkcxt.hollow.wrapper;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.TimeUnit;
import java.util.function.IntConsumer;

final class NativeHollow implements AutoCloseable {
    private final Process process;
    private final Path binary;
    private final boolean proxy;
    private final Thread shutdownHook;
    private volatile boolean closed;

    private NativeHollow(Process process, Path binary, boolean proxy) {
        this.process = process;
        this.binary = binary;
        this.proxy = proxy;
        shutdownHook = new Thread(this::close, "hollow-native-shutdown");
    }

    static NativeHollow startStandalone(String[] args) throws IOException {
        return start(List.of(args), null);
    }

    static NativeHollow startProxy(Path dataDirectory) throws IOException {
        Files.createDirectories(dataDirectory);
        return start(List.of("--config", "config.yml", "--set", "bind.ip=127.0.0.1"), dataDirectory);
    }

    private static NativeHollow start(List<String> args, Path workingDirectory) throws IOException {
        String target = target();
        boolean windows = target.startsWith("windows-");
        boolean proxy = workingDirectory != null;
        try {
            return startIn(args, workingDirectory, target, windows, proxy, null);
        } catch (IOException firstError) {
            if (!proxy) {
                throw firstError;
            }
            // Retry inside dataDirectory in case java.io.tmpdir is mounted noexec.
            Path fallbackRoot = workingDirectory.resolve(".hollow-native");
            Files.createDirectories(fallbackRoot);
            try {
                return startIn(args, workingDirectory, target, windows, true, fallbackRoot);
            } catch (IOException secondError) {
                firstError.addSuppressed(secondError);
                throw firstError;
            }
        }
    }

    private static NativeHollow startIn(
            List<String> args,
            Path workingDirectory,
            String target,
            boolean windows,
            boolean proxy,
            Path tempParent
    ) throws IOException {
        Path directory = tempParent == null
                ? Files.createTempDirectory("hollow-native-")
                : Files.createTempDirectory(tempParent, "bin-");
        Path binary = directory.resolve(windows ? "hollow.exe" : "hollow");
        try {
            try (var resource = NativeHollow.class.getResourceAsStream("/native/" + target)) {
                if (resource == null) {
                    throw new IOException("this JAR does not include " + target);
                }
                Files.copy(resource, binary);
            }
            if (!windows) {
                try {
                    Files.setPosixFilePermissions(binary, PosixFilePermissions.fromString("rwx------"));
                } catch (UnsupportedOperationException ignored) {
                    binary.toFile().setExecutable(true, true);
                }
            }

            var command = new ArrayList<String>(args.size() + 1);
            command.add(binary.toString());
            command.addAll(args);
            var builder = new ProcessBuilder(command);
            if (proxy) {
                builder.directory(workingDirectory.toFile());
                builder.environment().put("HOLLOW_EXIT_ON_STDIN_EOF", "1");
                builder.redirectOutput(ProcessBuilder.Redirect.INHERIT);
                builder.redirectError(ProcessBuilder.Redirect.INHERIT);
                builder.redirectInput(ProcessBuilder.Redirect.PIPE);
            } else {
                builder.inheritIO();
            }
            var backend = new NativeHollow(builder.start(), binary, proxy);
            try {
                Runtime.getRuntime().addShutdownHook(backend.shutdownHook);
            } catch (RuntimeException error) {
                backend.close();
                throw error;
            }
            return backend;
        } catch (IOException | RuntimeException error) {
            deleteExtractedBinary(binary);
            throw error;
        }
    }

    void onUnexpectedExit(IntConsumer handler) {
        process.onExit().thenAccept(exited -> {
            if (!closed) {
                handler.accept(exited.exitValue());
            }
        });
    }

    int waitFor() throws InterruptedException {
        return process.waitFor();
    }

    @Override
    public synchronized void close() {
        if (closed) {
            return;
        }
        closed = true;
        try {
            stop();
        } finally {
            if (Thread.currentThread() != shutdownHook) {
                try {
                    Runtime.getRuntime().removeShutdownHook(shutdownHook);
                } catch (IllegalStateException ignored) {
                    // The JVM is already running its shutdown hooks.
                }
            }
            deleteExtractedBinary(binary);
        }
    }

    private void stop() {
        if (!process.isAlive()) {
            return;
        }
        try {
            if (proxy) {
                // The child owns this pipe. The proxy keeps its own console input.
                try (var input = process.getOutputStream()) {
                    input.write("stop\n".getBytes(StandardCharsets.US_ASCII));
                } catch (IOException ignored) {
                    // The fallback will stop a child that has closed its input.
                }
                if (process.waitFor(2, TimeUnit.SECONDS)) {
                    return;
                }
            }
            process.destroy();
            if (!process.waitFor(5, TimeUnit.SECONDS)) {
                process.destroyForcibly();
                process.waitFor(1, TimeUnit.SECONDS);
            }
        } catch (InterruptedException error) {
            process.destroyForcibly();
            Thread.currentThread().interrupt();
        }
    }

    private static void deleteExtractedBinary(Path binary) {
        Path directory = binary.getParent();
        try {
            Files.deleteIfExists(binary);
            Files.deleteIfExists(directory);
        } catch (IOException ignored) {
            // The JVM removes these in reverse registration order.
            directory.toFile().deleteOnExit();
            binary.toFile().deleteOnExit();
        }
    }

    private static String target() {
        String os = System.getProperty("os.name").toLowerCase(Locale.ROOT);
        String arch = System.getProperty("os.arch").toLowerCase(Locale.ROOT);
        boolean x64 = arch.equals("amd64") || arch.equals("x86_64");
        boolean arm64 = arch.equals("aarch64") || arch.equals("arm64");
        if (os.startsWith("windows") && x64) {
            return "windows-x64.exe";
        }
        if (os.startsWith("linux")) {
            if (x64) {
                return "linux-x64-musl";
            }
            if (arm64) {
                return "linux-arm64-musl";
            }
        }
        if (os.startsWith("mac") && arm64) {
            return "macos-arm64";
        }
        throw new IllegalArgumentException("unsupported platform " + os + " " + arch);
    }
}
