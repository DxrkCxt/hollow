// SPDX-License-Identifier: GPL-3.0-only

package io.github.dxrkcxt.hollow.wrapper;

import net.md_5.bungee.api.plugin.Plugin;

import java.io.IOException;
import java.util.logging.Level;

public final class HollowBungee extends Plugin {
    private NativeHollow backend;

    @Override
    public synchronized void onEnable() {
        try {
            backend = NativeHollow.startProxy(getDataFolder().toPath());
            backend.onUnexpectedExit(code -> getLogger().log(
                    Level.SEVERE, "Native Hollow backend exited unexpectedly with code {0}", code));
        } catch (IOException | IllegalArgumentException error) {
            getLogger().log(Level.SEVERE, "Cannot start the native Hollow backend", error);
        }
    }

    @Override
    public synchronized void onDisable() {
        if (backend != null) {
            backend.close();
            backend = null;
        }
    }
}
