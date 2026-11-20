# Route a RustyConnector family to Hollow

Register Hollow as a Velocity Modern backend with the RustyConnector Velocity
v0.9.2 family API. In a local Podman smoke test with Velocity 4.3.1, benchmark
clients on protocols 767 (1.21) and 777 (26.3) reached Join Game through the
`lobby` family. Hollow received the forwarded client address.
[RustyConnector release](https://github.com/Aelysium-Group/rustyconnector-minecraft/releases/tag/v0.9.2)

1. Start Hollow on `127.0.0.1:25572` with `infoForwarding.type: MODERN` and the
   same forwarding secret as Velocity. Keep status replies enabled so the
   RustyConnector adapter can ping the backend during registration. [Velocity forwarding](https://docs.papermc.io/velocity/player-information-forwarding/)
2. Install the RustyConnector Velocity plugin and configure `lobby` as its
   root Scalar Family. Choose a unique backend ID such as `hollow-lobby`. The
   RustyConnector login hook selects a registered family member, so a regular
   Velocity server entry does not populate that family. [Families](https://wiki.aelysium.group/rusty-connector/concepts/families) · [Login route source](https://github.com/Aelysium-Group/rustyconnector-minecraft/blob/v0.9.2/velocity/src/main/java/group/aelysium/rustyconnector/plugin/velocity/event_handlers/velocity/OnPlayerChooseInitialServer.java)
3. In a separate Velocity plugin, declare `rustyconnector-velocity` as a
   dependency and call its public family registration API after it has initialized.
   Compile against the exact installed RustyConnector JAR on the classpath and
   package only your own bridge classes. The v0.9.2 JAR relocates the family handle
   type in its public method signature. [Proxy adapter](https://github.com/Aelysium-Group/rustyconnector-minecraft/blob/v0.9.2/velocity/src/main/java/group/aelysium/rustyconnector/plugin/velocity/VelocityProxyAdapter.java)

```java
import group.aelysium.rustyconnector.RC;
import group.aelysium.rustyconnector.proxy.family.Server;
import java.net.InetSocketAddress;
import java.util.Map;

// After Hollow starts listening and RustyConnector initializes.
var kernel = RC.P.Kernel();
var family = RC.P.Families().find("lobby");
var address = new InetSocketAddress("127.0.0.1", 25572);
var options = new Server.Configuration(
    "hollow-lobby", address, Map.of("softCap", 16, "hardCap", 20), 300
);
Server registration = kernel.registerServer(family, options);

// In the bridge's shutdown or backend-stop handler.
kernel.unregisterServer(registration);
```

For a long-lived bridge, renew `registration.setTimeout(300)` only while the
backend is healthy and cancel renewal before unregistering. RustyConnector
registers and removes the Velocity destination as part of these API calls. Give
the bridge its own plugin JAR so Hollow's default launcher remains independent
of the RustyConnector API. [RustyConnector core](https://github.com/Aelysium-Group/rustyconnector-core)
