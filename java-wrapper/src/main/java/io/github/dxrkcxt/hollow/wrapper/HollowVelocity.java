// SPDX-License-Identifier: GPL-3.0-only

package io.github.dxrkcxt.hollow.wrapper;

import com.google.inject.Inject;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.event.proxy.ProxyShutdownEvent;
import com.velocitypowered.api.plugin.annotation.DataDirectory;
import org.slf4j.Logger;

import java.io.IOException;
import java.nio.file.Path;

public final class HollowVelocity {
    private final Path dataDirectory;
    private final Logger logger;
    private NativeHollow backend;

    @Inject
    public HollowVelocity(@DataDirectory Path dataDirectory, Logger logger) {
        this.dataDirectory = dataDirectory;
        this.logger = logger;
    }

    @Subscribe
    public synchronized void onInitialize(ProxyInitializeEvent event) {
        try {
            backend = NativeHollow.startProxy(dataDirectory);
            backend.onUnexpectedExit(code ->
                    logger.error("Native Hollow backend exited unexpectedly with code {}", code));
        } catch (IOException | IllegalArgumentException error) {
            logger.error("Cannot start the native Hollow backend", error);
        }
    }

    @Subscribe
    public synchronized void onShutdown(ProxyShutdownEvent event) {
        if (backend != null) {
            backend.close();
            backend = null;
        }
    }
}
