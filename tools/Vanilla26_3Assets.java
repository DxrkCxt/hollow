// SPDX-License-Identifier: GPL-3.0-only

// Mojang's released 26.3 server jar has SHA-1 33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c.
// Use Java 25+ and Mojang's --reports entry point to unpack versions/ and libraries/.
// Run this source file with the unpacked server jar and all library jars on the classpath.
// It uses Mojang's configuration task serializers without starting a server.

import java.io.BufferedWriter;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.List;
import java.util.Set;
import java.util.stream.Collectors;
import java.util.zip.GZIPOutputStream;

import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistrySynchronization;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.resources.Identifier;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.KnownPack;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.tags.TagNetworkSerialization;
import net.minecraft.util.Util;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;

class Vanilla26_3Assets {
    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("Usage: Vanilla26_3Assets.java OUTPUT_DIRECTORY");
        }
        SharedConstants.tryDetectVersion();
        if (SharedConstants.getProtocolVersion() != 777) {
            throw new IllegalArgumentException("The released Minecraft 26.3 server jar is required");
        }
        Bootstrap.bootStrap();
        Path output = Files.createDirectories(Path.of(args[0]));
        var packs = new WorldLoader.PackConfig(
            ServerPacksSource.createVanillaTrustedRepository(),
            WorldDataConfiguration.DEFAULT,
            false,
            false
        );
        var config = new WorldLoader.InitConfig(
            packs, Commands.CommandSelection.DEDICATED, PermissionSet.ALL_PERMISSIONS
        );
        try {
            LayeredRegistryAccess<RegistryLayer> registries = WorldLoader.load(
                config,
                context -> new WorldLoader.DataLoadOutput<>(null, context.datapackDimensions()),
                (resources, reloadable, layers, ignored) -> {
                    try (resources) {
                        reloadable.updateComponentsAndStaticRegistryTags();
                        return layers;
                    }
                },
                Runnable::run,
                Runnable::run
            ).join();
            writeNetworkRegistries(registries, output);
            writeBlocks(output.resolve("blocks-26.3.txt.gz"));
            writeIds(BuiltInRegistries.ITEM, output.resolve("items-26.3.txt.gz"));
            writeIds(BuiltInRegistries.BLOCK_ENTITY_TYPE, output.resolve("block-entities-26.3.txt.gz"));
        } finally {
            Util.shutdownExecutors();
        }
    }

    private static void writeNetworkRegistries(
        LayeredRegistryAccess<RegistryLayer> layers, Path output
    ) throws IOException {
        var access = layers.compositeAccess();
        var serializationContext = access.createSerializationContext(NbtOps.INSTANCE);
        var requiredWithCore = new HashMap<Identifier, Set<Identifier>>();
        RegistrySynchronization.packRegistries(
            serializationContext, access, Set.of(new KnownPack("minecraft", "core", "26.3")),
            (key, entries) -> requiredWithCore.put(
                key.identifier(),
                entries.stream().filter(entry -> entry.data().isPresent())
                    .map(RegistrySynchronization.PackedRegistryEntry::id).collect(Collectors.toSet())
            )
        );
        var codec = new CompoundTag();
        RegistrySynchronization.packRegistries(
            serializationContext, access, Set.of(), (key, entries) -> {
                boolean isDimensionRegistry = key.identifier().toString().equals("minecraft:dimension_type");
                var required = requiredWithCore.get(key.identifier());
                var values = new ListTag();
                for (int index = 0; index < entries.size(); index++) {
                    var entry = entries.get(index);
                    var data = entry.data().orElseThrow();
                    var namedElement = new CompoundTag();
                    namedElement.putString("name", entry.id().toString());
                    namedElement.putInt("id", index);
                    namedElement.putByteArray("network_element", encodeNetworkNbt(data));
                    if (required.contains(entry.id())) {
                        namedElement.putBoolean("required_with_core", true);
                    }
                    if (isDimensionRegistry) {
                        namedElement.put("element", data);
                    }
                    values.add(namedElement);
                }
                var registry = new CompoundTag();
                registry.put("value", values);
                codec.put(key.identifier().toString(), registry);
            }
        );
        var networkTags = TagNetworkSerialization.serializeTagsToNetwork(layers);
        int tagCount = networkTags.values().stream().mapToInt(payload -> payload.tags().size()).sum();
        if (codec.size() != 32 || networkTags.size() != 15 || tagCount != 773) {
            throw new IllegalStateException(
                "Unexpected vanilla registry/tag counts: " + codec.size() + ", " + networkTags.size() + ", " + tagCount
            );
        }
        var tags = new CompoundTag();
        networkTags.forEach((key, payload) -> {
            var registry = new CompoundTag();
            payload.tags().forEach((id, values) ->
                registry.putIntArray(id.toString(), values.toIntArray())
            );
            tags.put(key.identifier().toString(), registry);
        });
        NbtIo.writeCompressed(codec, output.resolve("codec_26_3.nbt"));
        NbtIo.writeCompressed(tags, output.resolve("tags_26_3.nbt"));
    }

    private static byte[] encodeNetworkNbt(Tag data) {
        var bytes = new ByteArrayOutputStream();
        try (var output = new DataOutputStream(bytes)) {
            NbtIo.writeAnyTag(data, output);
        } catch (IOException error) {
            throw new UncheckedIOException(error);
        }
        return bytes.toByteArray();
    }

    private static void writeBlocks(Path path) throws IOException {
        try (var writer = textWriter(path)) {
            for (Block block : BuiltInRegistries.BLOCK) {
                var name = BuiltInRegistries.BLOCK.getKey(block);
                var definition = block.getStateDefinition();
                var props = List.copyOf(definition.getProperties());
                var states = definition.getPossibleStates();
                var defaultState = block.defaultBlockState();
                int minId = Block.getId(states.getFirst());
                for (int offset = 0; offset < states.size(); offset++) {
                    var state = states.get(offset);
                    if (Block.getId(state) != minId + offset) {
                        throw new IllegalStateException("Discontinuous states for " + name);
                    }
                    verifyStateOrder(state, props, offset);
                }
                writer.write(
                    name.getPath() + "\t" + minId + "\t" + Block.getId(defaultState) + "\t"
                    + defaultState.getLightEmission() + "\t" + defaultState.getLightDampening() + "\t"
                    + (defaultState.isSolidRender() ? "0" : "1") + "\t" + props.size() + "\t"
                    + Integer.toHexString(attributes(defaultState))
                );
                int defaults = attributes(defaultState);
                boolean first = true;
                for (int offset = 0; offset < states.size(); offset++) {
                    int flags = attributes(states.get(offset));
                    if (flags == defaults) {
                        continue;
                    }
                    writer.write(first ? '\t' : ',');
                    writer.write(Integer.toHexString(offset) + ":" + Integer.toHexString(flags));
                    first = false;
                }
                writer.write('\n');
                for (var prop : props) {
                    writeProperty(writer, prop);
                }
            }
        }
    }

    private static int attributes(BlockState block) {
        boolean fluid = !block.getFluidState().isEmpty();
        return block.getLightEmission() | block.getLightDampening() << 4
            | (block.isSolidRender() ? 0 : 1 << 8)
            | (block.isSolid() || fluid ? 1 << 9 : 0)
            | (fluid ? 1 << 10 : 0)
            | (block.isAir() ? 1 << 11 : 0);
    }

    private static void verifyStateOrder(BlockState state, List<Property<?>> props, int offset) {
        for (var prop : props.reversed()) {
            var values = prop.getPossibleValues();
            if (!state.getValue(prop).equals(values.get(offset % values.size()))) {
                throw new IllegalStateException("Unrepresentable state order: " + state);
            }
            offset /= values.size();
        }
        if (offset != 0) {
            throw new IllegalStateException("Unrepresentable state index: " + state);
        }
    }

    private static <T extends Comparable<T>> void writeProperty(
        BufferedWriter writer, Property<T> prop
    ) throws IOException {
        var values = prop.getPossibleValues();
        writer.write(prop.getName() + ":enum:" + values.size() + ":");
        for (int index = 0; index < values.size(); index++) {
            if (index != 0) {
                writer.write(',');
            }
            writer.write(prop.getName(values.get(index)));
        }
        writer.write('\n');
    }

    private static <T> void writeIds(Registry<T> registry, Path path) throws IOException {
        try (var writer = textWriter(path)) {
            for (T value : registry) {
                writer.write(registry.getKey(value).getPath() + "\t" + registry.getId(value) + "\n");
            }
        }
    }

    private static BufferedWriter textWriter(Path path) throws IOException {
        return new BufferedWriter(new OutputStreamWriter(
            new GZIPOutputStream(Files.newOutputStream(path)), StandardCharsets.UTF_8
        ));
    }
}
