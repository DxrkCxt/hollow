# Hollow Java wrapper

The release JAR includes Hollow for Windows x64, Linux x64 and ARM64, and macOS
ARM64. Run it with Java 17 or later and pass the usual Hollow arguments.

```sh
java -jar hollow-vX.Y.Z.jar --help
```

Put the same JAR in the `plugins/` directory on Velocity or BungeeCord. The
proxy starts Hollow in its plugin data directory and stops it when the proxy
shuts down. Add `127.0.0.1:25567` as a backend in the proxy configuration. If
you change `bind.port` in the generated Hollow `config.yml`, use that port in
the proxy configuration.

The plugin forces a loopback bind and uses its own console input. Configure
player forwarding in Hollow and in the proxy using the same mode and
credentials. [Hollow configuration](../docs/configuration.md)

## Packaging

Use JDK 21 or later and Maven. The build compiles against Velocity API
`3.5.1` from PaperMC and BungeeCord API `1.21-R0.3` from Maven Central.
Both APIs are supplied by the respective proxy at runtime.

With the native release binaries already in `dist/`, run:

```sh
sh java-wrapper/package.sh dist vX.Y.Z dist/hollow-vX.Y.Z.jar
```
