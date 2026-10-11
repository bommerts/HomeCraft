import { describe, expect, it } from 'vitest';
import { ancestors, buildTree, filterItems, findFolder, materialPath, objectPath, openingPath, searchWords, type LibItem } from './library-data';

const item = (key: string, name: string, catalog: 'core' | 'user', path: string[], kind: LibItem['kind'] = 'object', keywords: string[] = []): LibItem => ({
  key,
  id: key,
  name,
  kind,
  catalog,
  path,
  keywords,
});

describe('library catalog mapping', () => {
  it("puts our categories where Chief's Core Catalogs have them", () => {
    expect(objectPath('Cabinets/Base')).toEqual(['Architectural', 'Cabinets', 'Base']);
    expect(objectPath('Electrical/Outlets')).toEqual(['Architectural', 'Electrical', 'Outlets']);
    expect(objectPath('Fireplaces')).toEqual(['Architectural', 'Fireplaces']);
    expect(objectPath('Appliances/Kitchen')).toEqual(['Interiors', 'Appliances', 'Kitchen']);
    expect(objectPath('Plumbing/Bath')).toEqual(['Interiors', 'Bath and Kitchen Fixtures', 'Bath']);
    expect(objectPath('Furniture/Living Room')).toEqual(['Interiors', 'Furniture', 'Living Room']);
    expect(objectPath('Plants/Trees/Palms')).toEqual(['Exteriors', 'Plants', 'Trees', 'Palms']);
    expect(objectPath('Outdoor/Patio')).toEqual(['Exteriors', 'Outdoor', 'Patio']);
    expect(objectPath('Shapes')).toEqual(['Shapes']);
    expect(objectPath('Gadgets/Odd')).toEqual(['Other', 'Gadgets', 'Odd']);
  });

  it('files door, window and doorway styles under Architectural', () => {
    expect(openingPath('Doors/Hinged', 'door')).toEqual({ path: ['Architectural', 'Doors', 'Hinged'], kind: 'door' });
    expect(openingPath('Windows/Bay & Bow', 'window')).toEqual({ path: ['Architectural', 'Windows', 'Bay & Bow'], kind: 'window' });
    expect(openingPath('Openings', 'opening')).toEqual({ path: ['Architectural', 'Doorways'], kind: 'doorway' });
    expect(openingPath(undefined, 'window').path).toEqual(['Architectural', 'Windows']);
  });

  it("files materials under Core Catalogs > Materials and the user's own in User Catalog", () => {
    expect(materialPath('Flooring/Wood', 'My Materials')).toEqual({ catalog: 'core', path: ['Materials', 'Flooring', 'Wood'] });
    expect(materialPath('My Materials', 'My Materials')).toEqual({ catalog: 'user', path: ['Materials'] });
  });
});

describe('library tree and filters', () => {
  const items = [
    item('obj:sofa', 'Sofa', 'core', ['Interiors', 'Furniture', 'Living Room'], 'object', ['couch']),
    item('obj:bed', 'Queen Bed', 'core', ['Interiors', 'Furniture', 'Bedroom']),
    item('open:dh', 'Double-Hung Window', 'core', ['Architectural', 'Windows', 'Hung & Fixed'], 'window'),
    item('obj:base', 'Base Cabinet', 'core', ['Architectural', 'Cabinets', 'Base']),
    item('mat:mine', 'My Blue', 'user', ['Materials'], 'material'),
  ];
  const tree = buildTree(items);

  it('has Core Catalogs and User Catalog, with Architectural before Interiors and alphabetical folders', () => {
    expect(tree.map((r) => r.name)).toEqual(['Core Catalogs', 'User Catalog']);
    expect(tree[0].children.map((c) => c.name)).toEqual(['Architectural', 'Interiors']);
    expect(findFolder(tree, 'core/Interiors/Furniture')?.children.map((c) => c.name)).toEqual(['Bedroom', 'Living Room']);
    expect(findFolder(tree, 'user/Materials')?.items.map((i) => i.name)).toEqual(['My Blue']);
    expect(findFolder(tree, 'core/Nope')).toBeNull();
    expect(ancestors('core/Interiors/Furniture')).toEqual(['core', 'core/Interiors', 'core/Interiors/Furniture']);
  });

  it('lists a folder with its subfolders and narrows by every search parameter', () => {
    expect(filterItems(tree, { folder: 'core/Interiors', subfolders: true, terms: [] }).map((i) => i.name)).toEqual(['Queen Bed', 'Sofa']);
    expect(filterItems(tree, { folder: 'core/Interiors', subfolders: false, terms: [] })).toEqual([]);
    expect(filterItems(tree, { folder: null, subfolders: true, terms: ['couch'] }).map((i) => i.name)).toEqual(['Sofa']);
    expect(filterItems(tree, { folder: null, subfolders: true, terms: ['window', 'hung'] }).map((i) => i.name)).toEqual(['Double-Hung Window']);
    expect(filterItems(tree, { folder: null, subfolders: true, terms: ['Path: Architectural/Cabinets'] }).map((i) => i.name)).toEqual(['Base Cabinet']);
    expect(filterItems(tree, { folder: null, subfolders: true, terms: [], favorites: new Set(['obj:bed']) }).map((i) => i.name)).toEqual(['Queen Bed']);
    // A search inside a folder looks through its subfolders even with Search Subfolders off.
    expect(filterItems(tree, { folder: 'core/Interiors', subfolders: false, terms: ['sofa'] }).map((i) => i.name)).toEqual(['Sofa']);
  });

  it('splits search text into words, keeping quoted phrases', () => {
    expect(searchWords('base "wall cabinet"  36')).toEqual(['base', 'wall cabinet', '36']);
  });
});
