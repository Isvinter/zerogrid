import SwiftUI

/// "Packlisten" as a page over the sheet: the stored lists with how far each is
/// packed. A list opens from its row; closing it leads back here.
struct PackListsPage: View {
    @ObservedObject var pack: PackController
    /// Opens the packing list of a route (id, name).
    let openList: (_ route: String, _ name: String) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                PackMessageLine(pack: pack)
                if pack.lists.isEmpty {
                    if pack.overview == nil && pack.loading {
                        ProgressView()
                            .frame(maxWidth: .infinity)
                    } else {
                        Text(PackTexts.listsEmpty)
                            .font(.callout)
                            .foregroundStyle(ZG.Color.muted)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("pack-lists-empty")
                    }
                }
                ForEach(Array(pack.lists.enumerated()), id: \.element.routeId) { index, summary in
                    Button {
                        openList(summary.routeId, summary.routeName)
                    } label: {
                        HStack(spacing: ZG.Space.s2) {
                            Text(summary.routeName)
                                .foregroundStyle(ZG.Color.text)
                            Spacer(minLength: ZG.Space.s2)
                            Text(PackTexts.shortProgress(packed: summary.packed, total: summary.total))
                                .font(.callout)
                                .monospacedDigit()
                                .foregroundStyle(ZG.Color.muted)
                            Image(systemName: "chevron.right")
                                .font(.footnote.weight(.semibold))
                                .foregroundStyle(ZG.Color.muted)
                        }
                        .contentShape(Rectangle())
                    }
                    .accessibilityIdentifier("pack-list-\(index + 1)")
                }
            }
            .listStyle(.plain)
            .liveBar()
            .navigationTitle(PackTexts.tabLists)
            .navigationBarTitleDisplayMode(.inline)
            .refreshable { await MainActor.run { pack.refresh() } }
            .onAppear { pack.refresh() }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(PackTexts.done) { dismiss() }
                        .accessibilityIdentifier("pack-lists-done")
                }
            }
        }
    }
}
