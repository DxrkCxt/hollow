// SPDX-License-Identifier: GPL-3.0-only

package io.github.dxrkcxt.hollow.wrapper;

import java.io.IOException;

public final class HollowLauncher {
    public static void main(String[] args) {
        int status;
        try (var backend = NativeHollow.startStandalone(args)) {
            status = backend.waitFor();
        } catch (IOException | IllegalArgumentException error) {
            System.err.println("Cannot start Hollow: " + error.getMessage());
            status = 1;
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            status = 130;
        }
        System.exit(status);
    }
}
