#!/usr/bin/env python3
"""Stage missing scoped asset identities from pinned, local-only CASC sources.

The census selects product and kind. Each new owner uses an allowed source's
actual build. Existing owners remain independent leaf boundaries, and are
checked against their existing receipt; no canonical paths are written.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import shutil
import struct
import zlib

from apply_mount_model_assets import index_hashes, sha, validate
from asset_closure import RawByteGraph, normalized
from closure_casc import decode_blte, encoding_keys, load_indices, root_keys
from closure_receipts import MODEL_KINDS, asset_path, validate_receipt
from import_model_asset_chains import create_asset_receipt
from stage_pinned_asset_gaps import FLOOR, add_artifact, check_format, connect, lookup

PINNED = (
    ('wow_classic_beta', '1.60.1.70450', '84bea4233331e390fda8724c6f91ffa5', 'e425b37c5015f576e31cbeede4026ef3fa275cf3c61054e18db5ee54547fecba'),
    ('wow_classic_beta', '1.60.1.70790', '9006ba6948388dd0d4a0578e64b8a92e', 'aab5f9a1a7ea39e349a00920b422a07f8ed90a1c829f87cde24ab3249170b433'),
    ('wow_classic_beta', '1.60.1.70338', 'f6e309c700cea095978aeb5d85210df4', 'd4663e950f6c2760cad2a83b71aeb73bce6180fc04a9d916c873f2772001fce5'),
    ('wow', '12.1.5.70448', '88d5e8ef05ec5a8446cdec93d142d7c6', '2d3d10ef183bc308088f8b132029884c3153047bbff3d3896b3f8ca95c91017b'),
)


def authenticate_range(envelope, key, content, size):
    """Check full BLTE EKey, chunk extents/checksums and decoded CKey."""
    if len(envelope) < 39 or envelope[:16][::-1][:9] != bytes.fromhex(key)[:9]:
        raise ValueError('archive envelope key mismatch')
    if int.from_bytes(envelope[16:20], 'little') != len(envelope):
        raise ValueError('archive envelope size mismatch')
    blte = envelope[30:]
    if blte[:4] != b'BLTE':
        raise ValueError('missing BLTE signature')
    header = struct.unpack_from('>I', blte, 4)[0]
    if header:
        count = int.from_bytes(blte[9:12], 'big')
        if not count or header != 12 + 24 * count or header > len(blte):
            raise ValueError('invalid BLTE header extent')
        extent = sum(struct.unpack_from('>I', blte, 12 + 24 * i)[0] for i in range(count))
        if header + extent != len(blte):
            raise ValueError('BLTE chunk extent mismatch')
    if hashlib.md5(blte[:header] if header else blte).hexdigest() != key:
        raise ValueError('BLTE encoding key mismatch')
    decoded = decode_blte(blte)
    if len(decoded) != size or hashlib.md5(decoded).hexdigest() != content:
        raise ValueError('decoded size or content key mismatch')
    return decoded, hashlib.sha256(blte).hexdigest()


def read_range(install, location, key, content, size):
    archive, offset, length = location
    path = install / 'Data/data' / f'data.{archive:03d}'
    if offset + length > path.stat().st_size:
        raise ValueError('IDX archive range outside file')
    with path.open('rb') as stream:
        stream.seek(offset)
        envelope = stream.read(length)
    if len(envelope) != length:
        raise ValueError('short IDX archive range')
    decoded, digest = authenticate_range(envelope, key, content, size)
    return decoded, dict(archive=str(path), offset=offset, encoded_size=length, blte_sha256=digest)


class FrozenSource:
    def __init__(self, cache, specification):
        product, build, key, digest = specification
        self.directory = cache / product / key / 'schema-2'
        if sha(self.directory/'resolution.sqlite') != digest:
            raise ValueError(f'{build}: pinned resolution SHA256 differs')
        self.identity = dict(product=product, build=build, build_key=key, resolution_sha256=digest,
                             extraction_source='authenticated-frozen-local-casc-range')
        self.hashes = {name: sha(self.directory/name) for name in ('encoding.bin','root.bin','resolution.sqlite')}
        self.candidates = {}
        self.resolution = {}
        self.encodings = {}

    def prepare(self, ids):
        wanted = ids - self.candidates.keys()
        if not wanted:
            return
        roots = root_keys((self.directory/'root.bin').read_bytes(), wanted)
        with connect(self.directory/'resolution.sqlite') as db:
            for fdid in wanted:
                pair = lookup(db, fdid)
                if (pair[0] if pair else None) != (roots[fdid].hex() if fdid in roots else None):
                    raise ValueError(f'{self.identity["build"]} FDID {fdid}: root and resolution disagree')
                self.resolution[fdid] = pair
        keys = set(roots.values()) - self.encodings.keys()
        if keys:
            self.encodings.update(encoding_keys((self.directory/'encoding.bin').read_bytes(), keys))
        for fdid in wanted:
            pair = self.resolution[fdid]
            self.candidates[fdid] = self.describe(pair)

    def describe(self, pair):
        if pair is None:
            return dict(status='root_absent')
        content, resolution_key = pair
        proof = dict(content_key=content, resolution_encoding_key=resolution_key)
        encoded = self.encodings.get(bytes.fromhex(content))
        if encoded is None:
            return dict(proof,status='encoding_absent')
        size, keys = encoded
        if bytes.fromhex(resolution_key) not in keys:
            raise ValueError('resolution EKey absent from pinned encoding table')
        return dict(proof,status='located',decoded_size=size,encoding_keys=[k.hex() for k in keys])

    def extract(self, fdid, kind, install, indices):
        proof = dict(self.candidates[fdid], identity=self.identity)
        if proof['status'] != 'located':
            return None, proof
        attempts = []
        keys = sorted(proof['encoding_keys'],key=lambda k:k != proof['resolution_encoding_key'])
        for key in keys:
            location = indices.get(bytes.fromhex(key)[:9])
            if location is None:
                attempts.append(dict(encoding_key=key,status='idx_absent'))
                continue
            try:
                raw, local = read_range(install, location, key, proof['content_key'], proof['decoded_size'])
            except (OSError, ValueError, struct.error, zlib.error) as error:
                attempts.append(dict(encoding_key=key,status='archive_failed',error=str(error)))
                continue
            proof.update(encoding_key=key,local_archive=local,decoded_sha256=hashlib.sha256(raw).hexdigest(),
                         decoded_header=raw[:32].hex(),attempts=attempts)
            try:
                check_format(raw, kind, proof['content_key'])
            except (ValueError, KeyError, struct.error) as error:
                return None, dict(proof,status='format_failed',error=str(error))
            return raw, dict(proof,status='authenticated')
        return None, dict(proof,status='local_source_absent_or_unreadable',attempts=attempts)


class ModelEdges:
    receipt_audit = True

    def __init__(self, product, local, runtime):
        self.product, self.local, self.runtime = product, local, runtime
        self.edges = []
        self.issues = []

    def add(self, fdid, kind, reason, parent=None, alias=None):
        if fdid:
            if kind not in MODEL_KINDS:
                raise ValueError(f'unsupported scoped dependency kind {kind}')
            self.edges.append(dict(product=self.product,fdid=fdid,kind=kind,parent=parent,reason=reason))

    def named(self, logical, kind, reason, parent):
        path = normalized(logical)
        row = self.local.execute('SELECT fdid FROM local_listfile_entries WHERE lower_path=?',(path,)).fetchone() if self.local else None
        if row is None:
            row = self.runtime.execute('SELECT fdid FROM listfile_entries WHERE lower_path=?',(path,)).fetchone()
        if row is None:
            self.issues.append(dict(parent=parent,kind=kind,path=logical,reason=reason,status='named_source_absent'))
        else:
            self.add(row[0],kind,reason,parent)

    def resolve(self, *_):
        pass

    def expand(self, fdid, kind, raw):
        if kind in ('m2','skel'):
            RawByteGraph.expand_model(self,fdid,kind,raw)


def identity(row):
    return row['product'], row['fdid'], row['kind']


def existing_owners(data, wanted):
    owners = {}
    for path in sorted((data/'cache').glob('model-asset-index*.json')):
        document = json.loads(path.read_text())
        for row in document['assets']:
            key = identity(row)
            if key in wanted:
                if key in owners:
                    raise ValueError(f'duplicate existing asset owner {key}')
                owners[key] = row
        del document
    return owners


def verify_owner(data, row):
    validate_receipt(row)
    path = data/row['path']
    raw = path.read_bytes()
    if (len(raw),hashlib.sha256(raw).hexdigest(),hashlib.md5(raw).hexdigest()) != (row['bytes'],row['sha256'],row['content_key']):
        raise ValueError(f'existing owner payload mismatch: {row["path"]}')
    check_format(raw,row['kind'],row['content_key'])


def write_payload(package, data, row, raw, artifacts):
    relative = row['path']
    target = data/relative
    if target.exists():
        if sha(target) != row['sha256'] or target.stat().st_size != row['bytes']:
            raise ValueError(f'conflicting canonical payload {relative}')
        return 'verified_existing'
    if shutil.disk_usage(package).free - len(raw) < FLOOR:
        raise RuntimeError('disk admission floor reached')
    dest = package/relative
    dest.parent.mkdir(parents=True,exist_ok=True)
    with dest.open('xb') as stream:
        stream.write(raw)
    add_artifact(artifacts,package,data,dest)
    return 'extracted'


def authenticate(request, sources, install, index, local, runtime):
    attempts=[]
    for source in sources:
        if source.identity['product'] != request['product']:
            continue
        raw,proof=source.extract(request['fdid'],request['kind'],install,index)
        attempts.append(proof)
        if raw is None:
            continue
        edges=ModelEdges(request['product'],local,runtime)
        try:
            edges.expand(request['fdid'],request['kind'],raw)
        except (ValueError, KeyError, struct.error, UnicodeError) as error:
            proof.update(status='dependency_parse_failed',error=str(error))
            continue
        return raw,attempts,edges
    return None,attempts,None


def stage(args):
    data,package=args.data,args.package
    package.mkdir(exist_ok=False)
    proof_dir=package/'_proof';proof_dir.mkdir()
    inputs=index_hashes(data)
    source_inventory=json.loads(args.availability.read_text())['builds']
    expected={s['build_key']:s for s in source_inventory}
    roots=[json.loads(line) for line in args.inventory.open()]
    requests={}
    for row in roots:
        if row['present'] or not row['receipt_selected'] or row['type'] not in MODEL_KINDS or row['locations']:
            raise ValueError('inventory must contain only missing unowned scoped identities')
        request=dict(product=row['requested_product'],fdid=row['fdid'],kind=row['type'],origin='census',source_edges=row['source_edges'])
        if identity(request) in requests:
            raise ValueError('duplicate census identity')
        requests[identity(request)]=request
    initial=set(requests)
    sources=[FrozenSource(args.cache,spec) for spec in PINNED]
    for source in sources:
        ids={i[1] for i in initial if i[0]==source.identity['product']}
        source.prepare(ids)
        for fdid in ids:
            previous=expected[source.identity['build_key']]['rows'][str(fdid)]
            current=source.candidates[fdid]
            if previous['status'] != 'local_index_candidate' or current['status']!='located' or any(
                current[k]!=previous[k] for k in ('content_key','resolution_encoding_key','encoding_keys')) or current['decoded_size'] != previous['decoded_bytes']:
                raise ValueError(f'FDID {fdid}: pinned candidate differs from census')
    indices,_,index_files=load_indices(args.install)
    runtime=connect(data/'cache/runtime-listfile.sqlite')
    local=connect(data/'local-listfile-cache.sqlite') if (data/'local-listfile-cache.sqlite').is_file() else None
    pending=list(sorted(initial)); results={}; rows=defaultdict(list); artifacts=[]; all_edges=[]; issues=[]
    with (proof_dir/'classifications.jsonl').open('w') as ledger:
        while pending:
            owners=existing_owners(data,set(pending))
            for source in sources:
                source.prepare({key[1] for key in pending if key[0]==source.identity['product'] and key not in owners})
            following=[]
            for key in pending:
                request=requests[key]
                result=dict(request=request)
                if key in owners:
                    owner=owners[key]
                    try:
                        verify_owner(data,owner)
                    except (OSError,ValueError,struct.error) as error:
                        result.update(status='blocked_existing_owner',error=str(error),receipt=owner)
                    else:
                        result.update(status='existing_owner',receipt=owner)
                else:
                    raw,attempts,edges=authenticate(request,sources,args.install,indices,local,runtime)
                    result['sources']=attempts
                    if raw is None:
                        result['status']='blocked_source'
                    else:
                        source=attempts[-1];build=source['identity'];path=asset_path(key[0],build['build_key'],key[1],key[2])
                        relative=str(Path(path).relative_to(Path('products')/key[0]/build['build_key']))
                        receipt=create_asset_receipt(build,key[1],key[2],relative,raw,source['content_key'])
                        receipt.update(encoding_key=source['encoding_key'],local_archive=source['local_archive'])
                        validate_receipt(receipt)
                        try:
                            disposition=write_payload(package,data,receipt,raw,artifacts)
                        except ValueError as error:
                            result.update(status='blocked_destination',error=str(error))
                        else:
                            result.update(status='staged',receipt=receipt,disposition=disposition)
                            rows[build['build_key']].append(receipt)
                            all_edges.extend(edges.edges);issues.extend(edges.issues)
                            for edge in edges.edges:
                                child=identity(edge)
                                if child not in requests:
                                    requests[child]=dict(product=child[0],fdid=child[1],kind=child[2],origin='dependency')
                                    following.append(child)
                results[key]=result
                ledger.write(json.dumps(result,separators=(',',':'))+'\n')
                ledger.flush()
            print('frontier',len(pending),'next',len(following),'staged',sum(map(len,rows.values())),flush=True)
            pending=sorted(following)
    if index_hashes(data)!=inputs:
        raise ValueError('canonical model index inputs changed during staging')
    for source in sources:
        if any(sha(source.directory/name)!=digest for name,digest in source.hashes.items()):
            raise ValueError('pinned source inputs changed during staging')
    for key,receipts in rows.items():
        source=next(s for s in sources if s.identity['build_key']==key)
        build=source.identity['build'].split('.')[-1]
        dest=package/'cache'/f'model-asset-index-{args.fragment}-{build}.json'
        dest.parent.mkdir(exist_ok=True)
        dest.write_text(json.dumps(dict(version=1,assets=receipts,aliases=[],chains=[source.identity]),indent=2)+'\n')
        add_artifact(artifacts,package,data,dest)
    (proof_dir/'dependency-edges.json').write_text(json.dumps(all_edges,indent=2)+'\n')
    (proof_dir/'dependency-issues.json').write_text(json.dumps(issues,indent=2)+'\n')
    (proof_dir/'source-identities.json').write_text(json.dumps(dict(sources=[dict(s.identity,hashes=s.hashes) for s in sources],index_files=index_files,inventory_sha256=sha(args.inventory),availability_sha256=sha(args.availability)),indent=2)+'\n')
    counts=Counter((r['request']['origin'],r['request']['product'],r['request']['kind'],r['status']) for r in results.values())
    summary=[dict(origin=k[0],product=k[1],kind=k[2],status=k[3],count=v) for k,v in sorted(counts.items())]
    (proof_dir/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    plan=dict(canonical_data=str(args.canonical),package=str(package),expected_index_inputs=inputs,artifacts=artifacts,added_bytes=sum(a['bytes'] for a in artifacts))
    (package/'manifest.json').write_text(json.dumps(plan,indent=2)+'\n')
    print(json.dumps(summary,indent=2),flush=True)
    print('manifest',sha(package/'manifest.json'),'artifacts',len(artifacts),'bytes',plan['added_bytes'],flush=True)
    validate(package)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('data','canonical','package','inventory','availability','cache','install'):
        parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--fragment',required=True)
    stage(parser.parse_args())


if __name__=='__main__':
    main()
