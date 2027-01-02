// The tool namespaces extensions declare, which code mode lists and the tool task reads to know which are pending.
/**
 * The namespaces the extensions declare, theirs (`namespace`, `namespaces`) and their tools' own, by name (the first
 * declaration of a name wins), sorted by name.
 */
export function declaredNamespaces(extensions) {
    const byName = new Map();
    const declare = (namespace) => {
        if (namespace !== undefined && !byName.has(namespace.name))
            byName.set(namespace.name, namespace);
    };
    for (const { namespace, namespaces, tools } of extensions) {
        declare(namespace);
        for (const declared of namespaces ?? [])
            declare(declared);
        for (const tool of tools ?? [])
            declare(tool.namespace);
    }
    return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));
}
/** The names of the declared namespaces that are pending (`ToolNamespace.pending`: their tools may still arrive). */
export function pendingNamespaces(extensions) {
    return declaredNamespaces(extensions).flatMap((namespace) => (namespace.pending === true ? [namespace.name] : []));
}
//# sourceMappingURL=namespaces.js.map